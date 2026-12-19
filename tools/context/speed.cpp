// Native experiment, not part of the SDK. Build instructions in SPEED.md.
#include <unicode/normalizer2.h>
#include <unicode/uchar.h>
#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <fstream>
#include <iostream>
#include <map>
#include <numeric>
#include <stdexcept>
#include <unordered_map>
#include <vector>

using namespace std;
using Clock = chrono::steady_clock;
using Text = u32string;
using Hits = vector<pair<int,int>>;
using U = uint64_t;
constexpr int Max = 64;

Text clean(const string& raw) {
    UErrorCode status = U_ZERO_ERROR;
    static auto nfkc = icu::Normalizer2::getNFKCInstance(status);
    icu::UnicodeString normalized;
    nfkc->normalize(icu::UnicodeString::fromUTF8(raw), normalized, status);
    if (U_FAILURE(status)) throw runtime_error("NFKC");
    normalized.foldCase();
    Text out;
    for (int i=0; i<normalized.length();) {
        UChar32 c = normalized.char32At(i);
        i += U16_LENGTH(c);
        if (u_isalpha(c) || (U_GET_GC_MASK(c) & U_GC_N_MASK)) out.push_back(c);
    }
    return out;
}

vector<string> fields(const string& line) {
    vector<string> parts;
    size_t start=0;
    for (;;) {
        auto end = line.find('\t',start);
        parts.push_back(line.substr(start,end-start));
        if (end==string::npos) return parts;
        start = end+1;
    }
}

U context(const string& genre,const string& locale) {
    static map<string,int> ids;
    U mask=0;
    auto add=[&](string s){
        int id=ids.emplace(s,int(ids.size())).first->second;
        if (id>=64) throw runtime_error("context mask capacity");
        mask |= U(1)<<id;
    };
    if (!genre.empty()) {
        add("g/"+genre);
        if (genre.find("_statement")!=string::npos) add("family/statement");
    }
    if (!locale.empty()) {
        auto dash=locale.find('-');
        add("l/"+locale.substr(0,dash));
        if (dash!=string::npos) add("r/"+locale);
    }
    return mask;
}

int radius(int n) { return n<4 ? 0 : n<8 ? 1 : 2; }

// Independent scalar reference for the bit-parallel distance implementation.
int reference(const Text& a,const Text& b) {
    int row[Max+1];
    iota(row,row+b.size()+1,0);
    for (auto x:a) {
        int prev=row[0]++;
        for (int j=1;j<=int(b.size());++j) {
            int next=min({row[j]+1,row[j-1]+1,prev+(x!=b[j-1])});
            prev=row[j];
            row[j]=next;
        }
    }
    return row[b.size()];
}

// Myers bit-vector Levenshtein. Colliding code points are checked explicitly.
struct Pattern {
    U masks[128]{}, last;
    int n;
    const Text& s;
    explicit Pattern(const Text& q):last(U(1)<<(q.size()-1)),n(q.size()),s(q) {
        for (int i=0;i<n;i++) masks[q[i]%128] |= U(1)<<i;
    }
    int distance(const Text& t) const {
        U pos=~U(0),neg=0;
        int score=n;
        for (auto c:t) {
            U eq=masks[c%128];
            if (eq && (s[__builtin_ctzll(eq)]!=c || (eq&(eq-1)))) {
                for (U m=eq;m;m&=m-1) {
                    int i=__builtin_ctzll(m);
                    if (s[i]!=c) eq &= ~(U(1)<<i);
                }
            }
            U v=eq|neg, h=(((eq&pos)+pos)^pos)|eq;
            U plus=neg|~(h|pos),minus=h&pos;
            score+=bool(plus&last)-bool(minus&last);
            plus=(plus<<1)|1;
            pos=(minus<<1)|~(v|plus);
            neg=plus&v;
        }
        return score;
    }
};

struct Node { int first=-1, sibling=-1, id=-1; char32_t ch=0; };
struct Sense { int role; U mask; };
struct Span { string raw; U mask; };
using Doc=vector<Span>;

struct Index {
    vector<Text> keys;
    array<vector<int>,Max+1> lengths;
    vector<vector<Sense>> senses;
    unordered_map<Text,int> exact;
    vector<Node> trie{Node{}};
    // Chained hash buckets store only key IDs. Any collision is harmless:
    // every candidate is verified with the full key and original query.
    struct Link { int key,next; };
    vector<int> heads;
    vector<Link> links;
    vector<unsigned> visited;
    unsigned epoch=0;
    int longest=0;
    long long checks=0;
    explicit Index(string file) {
        ifstream f(file);
        map<string,int> roles;
        string line;
        while (getline(f,line)) {
            auto p=fields(line);
            Text t=clean(p.at(0));
            if (t.empty() || t.size()>Max-2) throw runtime_error("unsupported key");
            int id=keys.size();
            if (exact.emplace(t,id).second) {
                lengths[t.size()].push_back(id);
                keys.push_back(t);
                senses.emplace_back();
                longest=max(longest,int(t.size()));
            }
            int role=roles.emplace(p.at(1),int(roles.size())).first->second;
            if (role>=32) throw runtime_error("role capacity");
            senses.back().push_back({role,context(p.at(2),p.at(3))});
        }
        if (!keys.size()) throw runtime_error("empty lexicon");
        visited.resize(keys.size());
    }
    void buildTrie() {
        for (int i=0;i<int(keys.size());i++) {
            int node=0;
            for (auto c:keys[i]) {
                int p=trie[node].first;
                while (p>=0 && trie[p].ch!=c) p=trie[p].sibling;
                if (p<0) {
                    p=trie.size();
                    trie.push_back({-1,trie[node].first,-1,c});
                    trie[node].first=p;
                }
                node=p;
            }
            trie[node].id=i;
        }
    }
    static int pieces(int len) { return len<6 ? 2 : 3; }
    int bucket(const Text& t,int start,int count,int len,int part) const {
        uint32_t h=4*len+part;
        for (int i=0;i<count;i++) h=(h^t[start+i])*16777619u;
        h^=h>>16;
        return h & (heads.size()-1);
    }
    void buildParts() {
        size_t size=1;
        while (size<4*keys.size()) size*=2;
        heads.assign(size,-1);
        for (int id=0;id<int(keys.size());id++) {
            auto& t=keys[id];
            int len=t.size(),k=pieces(len);
            if (len<3) continue;
            for (int i=0;i<k;i++) {
                int start=len*i/k, count=len*(i+1)/k-start;
                int b=bucket(t,start,count,len,i);
                links.push_back({id,heads[b]});
                heads[b]=int(links.size())-1;
            }
        }
    }
    void walk(int parent,int depth,const int* prev,const Text& q,int r,Hits& hits) {
        int n=q.size(),row[Max+1];
        for (int i=trie[parent].first;i>=0;i=trie[i].sibling) {
            int lo=max(1,depth-r),hi=min(n,depth+r);
            int low=row[lo-1]=lo==1 ? depth : r+1;
            for (int j=lo;j<=hi;j++) {
                row[j]=min({prev[j]+1,row[j-1]+1,prev[j-1]+(trie[i].ch!=q[j-1])});
                low=min(low,row[j]);
            }
            if (hi<n) row[hi+1]=r+1;
            if (low>r) continue;
            if (trie[i].id>=0 && hi==n && row[n]<=r) hits.emplace_back(trie[i].id,row[n]);
            if (depth<n+r) walk(i,depth+1,row,q,r,hits);
        }
    }
    enum Method { Scan, Trie, Parts, Oracle };
    void find(const Text& q,Method method,Hits& hits) {
        hits.clear();
        int n=q.size(),r=radius(n);
        if (!n || n>longest+r) return;
        auto e=exact.find(q);
        if (e!=exact.end()) { hits.emplace_back(e->second,0); return; }
        if (!r) return;
        if (method==Trie) {
            int row[Max+1];
            iota(row,row+n+1,0);
            walk(0,1,row,q,r,hits);
            return;
        }
        if (n>Max) throw runtime_error("unsupported query");
        Pattern pattern(q);
        auto verify=[&](int id){
            if (abs(n-int(keys[id].size()))>r) return;
            ++checks;
            int d=method==Oracle ? reference(q,keys[id]) : pattern.distance(keys[id]);
            if (d<=r) hits.emplace_back(id,d);
        };
        if (method==Scan) {
            for (int len=n-r;len<=min(n+r,longest);len++)
                for (int id:lengths[len]) verify(id);
            return;
        }
        if (method!=Parts) {
            for (int id=0;id<int(keys.size());id++) verify(id);
            return;
        }
        if (++epoch==0) { fill(visited.begin(),visited.end(),0); ++epoch; }
        for (int len=n-r;len<=min(n+r,longest);len++) {
            int k=pieces(len);
            for (int i=0;i<k;i++) {
                int start=len*i/k,count=len*(i+1)/k-start;
                for (int offset=-r;offset<=r;offset++) {
                    int j=start+offset;
                    if (j<0 || j+count>n || abs(offset)+abs(n-len-offset)>r) continue;
                    int b=bucket(q,j,count,len,i);
                    for (int l=heads[b];l>=0;l=links[l].next) {
                        int id=links[l].key;
                        if (visited[id]==epoch) continue;
                        visited[id]=epoch;
                        verify(id);
                    }
                }
            }
        }
    }
    // Sparse vector and top role, with a cosine coordinate for each active role.
    U rank(const Text& q,U mask,const Hits& hits) const {
        if (hits.empty()) return 0;
        array<double,32> scores{};
        for (auto [id,d]:hits) {
            double lex=1.-double(d)/max(q.size(),keys[id].size());
            for (auto [role,m]:senses[id]) {
                auto pop=[](U x){return __builtin_popcountll(x);};
                double sim=mask&&m ? pop(mask&m)/sqrt(double(pop(mask)*pop(m))) : .25;
                scores[role]=max(scores[role],lex*(1+.15*(sim-.25)));
            }
        }
        int top=max_element(scores.begin(),scores.end())-scores.begin();
        double norm=sqrt(inner_product(scores.begin(),scores.end(),scores.begin(),0.));
        return (U(top+1)<<32)+U(1e6*scores[top]/norm);
    }
};

double micros(Clock::time_point start) {
    return chrono::duration<double,micro>(Clock::now()-start).count();
}

void verify(Index& idx,const vector<Doc>& docs) {
    Hits ref,h;
    int checked=0,exact=0,fuzzy=0,miss=0,skip=0;
    auto check=[&](const Text& q) {
        idx.find(q,Index::Oracle,ref);
        for (auto m:{Index::Scan,Index::Trie,Index::Parts}) {
            idx.find(q,m,h);
            sort(h.begin(),h.end());
            if (ref!=h) throw runtime_error("search mismatch at case "+to_string(checked));
        }
        ++checked;
    };
    for (auto& doc:docs) for (auto& span:doc) {
        auto q=clean(span.raw);
        check(q);
        if (!ref.empty()) (ref[0].second ? fuzzy : exact)++;
        else if (!radius(q.size()) || int(q.size())>idx.longest+2) ++skip;
        else ++miss;
    }
    cout<<" exact/fuzzy/miss/skipped "<<exact<<" "<<fuzzy<<" "<<miss<<" "<<skip;
    for (size_t i=0;i<idx.keys.size();i+=max(size_t(1),idx.keys.size()/100)) {
        auto t=idx.keys[i];
        auto mid=t.size()/2;
        check(t.substr(1));
        check(t.substr(0,mid)+U"漢"+t.substr(mid));
        t[mid]^=128; // deliberate low-bit collision in the pattern table
        check(t);
        check(t+U"9");
    }
    cout<<" checks "<<checked<<endl;
}

volatile U sink=0;
void bench(Index& idx,const vector<Doc>& docs,Index::Method m,int rounds) {
    vector<double> totals;
    vector<vector<double>> times(docs.size());
    Hits hits;
    long long checks=0,spans=0;
    for (int round=-1;round<rounds;round++) {
        U total=0;
        idx.checks=0;
        double elapsed=0;
        for (size_t i=0;i<docs.size();i++) {
            auto start=Clock::now();
            for (auto& s:docs[i]) {
                auto q=clean(s.raw);
                idx.find(q,m,hits);
                total+=idx.rank(q,s.mask,hits);
            }
            double us=micros(start);
            if (round>=0) times[i].push_back(us);
            elapsed+=us;
            if (!round) spans+=docs[i].size();
        }
        if (round>=0) totals.push_back(elapsed);
        checks=idx.checks;
        sink=total;
    }
    auto quantile=[](vector<double>& v,double p) {
        sort(v.begin(),v.end());
        return v[size_t(ceil(v.size()*p))-1];
    };
    vector<double> means;
    for (auto& v:times) means.push_back(quantile(v,.5));
    auto name=m==Index::Scan ? "scan" : m==Index::Trie ? "trie" : "parts";
    cout<<name<<" us/span "<<quantile(totals,.5)/spans<<" doc p50/p95/max us "
        <<quantile(means,.5)<<" "<<quantile(means,.95)<<" "<<means.back()
        <<" verifications "<<checks<<" checksum "<<sink<<endl;
}

int main(int argc,char** argv) {
    if (argc<3) return 2;
    vector<Doc> docs;
    ifstream f(argv[1]);
    string line;
    while (getline(f,line)) {
        auto p=fields(line);
        size_t id=stoul(p.at(0));
        if (docs.size()<=id) docs.resize(id+1);
        if (clean(p.at(3))!=clean(p.at(4))) throw runtime_error("normalization mismatch");
        docs[id].push_back({p[3],context(p[1],p[2])});
    }
    if (docs.empty()) throw runtime_error("empty sample");
    for (int i=2;i<argc;i++) {
        Index idx(argv[i]);
        auto start=Clock::now();
        idx.buildTrie();
        auto trieUs=micros(start);
        start=Clock::now();
        idx.buildParts();
        auto partsUs=micros(start);
        cout<<argv[i]<<" keys "<<idx.keys.size()<<" trie/parts build us "<<trieUs<<" "<<partsUs
            <<" index bytes "<<idx.trie.size()*sizeof(Node)<<" "
            <<idx.heads.size()*sizeof(int)+idx.links.size()*sizeof(Index::Link)
             +idx.visited.size()*sizeof(unsigned);
        verify(idx,docs);
        bench(idx,docs,Index::Scan,3);
        auto checksum=sink;
        for (auto m:{Index::Trie,Index::Parts}) {
            bench(idx,docs,m,7);
            if (sink!=checksum) throw runtime_error("ranking mismatch");
        }
    }
}
