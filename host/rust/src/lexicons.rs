//! Generated from lexicons/*.tsv built-ins by tools/compose_lexicon.py --rust.
//! Import individual shards or pass a composition to Dictionary::from_shards.
pub mod ar {
    pub mod generic {
        pub const SHARD: &str = "010ar--\tالإجمالي\n010ar--\tالمجموع\n020ar--\tالمجموع الفرعي\n030ar--\tالضريبة\n070ar--\tخصم\n110ar--\tالمبلغ المستحق\n150ar--\tرقم الحساب\n220ar--\tرقم البطاقة\n";
    }
    pub mod receipt {
        pub const SHARD: &str = "041ar--\tنقدا\n051ar--\tالباقي\n061ar--\tإكرامية\n081ar--\tعدد الأصناف\n621ar--\tإيصال\n";
    }
    pub mod statement {
        pub const SHARD: &str = "122ar--\tالرصيد\n132ar--\tدائن\n142ar--\tمدين\n";
    }
    pub mod identity {
        pub const SHARD: &str = "163ar--\tالاسم\n173ar--\tالعنوان\n183ar--\tالبريد الإلكتروني\n193ar--\tالهاتف\n203ar--\tرقم الهوية\n213ar--\tتاريخ الميلاد\n";
    }
    pub mod document {
        pub const SHARD: &str = "094ar--\tالتاريخ\n104ar--\tالوقت\n";
    }
    pub const RECEIPTS: &[&str] = &[super::ar::generic::SHARD, super::ar::receipt::SHARD, super::ar::document::SHARD];
    pub const STATEMENTS: &[&str] = &[super::ar::generic::SHARD, super::ar::statement::SHARD, super::ar::document::SHARD];
    pub const INVOICES: &[&str] = &[super::ar::generic::SHARD, super::ar::document::SHARD];
    pub const FINANCE: &[&str] = &[super::ar::generic::SHARD, super::ar::receipt::SHARD, super::ar::statement::SHARD, super::ar::document::SHARD];
    pub const IDENTITY: &[&str] = &[super::ar::identity::SHARD];
    pub const DOCUMENT: &[&str] = &[super::ar::document::SHARD];
}
pub mod da {
    pub mod generic {
        pub const SHARD: &str = "010da--\tbeløb i alt\n010da--\ti alt\n010da--\ti alt inkl moms\n010da--\ttotal\n010da--\ttotal inkl moms\n020da--\tdelsum\n020da--\ti alt ekskl moms\n020da--\tsubtotal\n030da--\theraf moms\n030da--\tmoms\n030da--\ttotal moms\n070da--\trabat\n110da--\tat betale\n110da--\ttil betaling\n150da--\tIBAN\n150da--\tkontonummer\n220da--\tkortnummer\n480da--\tfakturanummer\n490da--\tbestillingsnummer\n490da--\tordrenummer\n690da--\tindbetaling\n710da--\tnettoløn\n720da--\tbruttoløn\n";
    }
    pub mod receipt {
        pub const SHARD: &str = "041da--\tkontant\n041da--\tkontant modtaget\n041da--\tkontanter\n041da--\tmodtaget kontant\n051da--\tbyttepenge\n051da--\tretur\n061da--\tdrikkepenge\n081da--\tantal varer\n551da--\tafrunding\n561da--\tservicegebyr\n571da--\tinkl\n581da--\tefter afrunding\n601da--\tbetalingskort\n601da--\tbetalt med kort\n601da--\tkortbetaling\n601da--\tmastercard\n601da--\tvisa\n621da--\tkassebon\n621da--\tkvittering\n651da--\tApS\n871da--\tautorisation\n871da--\tautorisationskode\n881da--\tchip\n881da--\tkontaktløs\n881da--\tkontaktløst\n";
    }
    pub mod statement {
        pub const SHARD: &str = "122da--\tsaldo\n132da--\tkredit\n142da--\tdebet\n592da--\tbank\n672da--\tindgående saldo\n672da--\tprimosaldo\n682da--\tudgående saldo\n682da--\tultimosaldo\n702da--\tminimumsbetaling\n862da--\tmislykkedes\n";
    }
    pub mod identity {
        pub const SHARD: &str = "163da--\tkundenavn\n163da--\tnavn\n173da--\tadresse\n173da--\tfaktureringsadresse\n183da--\te-mail\n193da--\tmob\n193da--\ttel\n193da--\ttelefon\n193da--\ttelefonnummer\n203da--\tCPR\n203da--\tCPR-nummer\n203da--\tpersonnummer\n213da--\tfødselsdato\n273da--\tfornavn\n283da--\tefternavn\n293da--\tpostnummer\n";
    }
    pub mod document {
        pub const SHARD: &str = "094da--\tdato\n094da--\tkøbsdato\n104da--\tklokken\n104da--\ttid\n104da--\ttidspunkt\n394da--\tforfaldsdato\n404da--\tfakturadato\n664da--\tapr\n664da--\taug\n664da--\tdec\n664da--\tfeb\n664da--\tjan\n664da--\tjul\n664da--\tjun\n664da--\tmaj\n664da--\tmar\n664da--\tnov\n664da--\tokt\n664da--\tsep\n";
    }
    pub const RECEIPTS: &[&str] = &[super::da::generic::SHARD, super::da::receipt::SHARD, super::da::document::SHARD];
    pub const STATEMENTS: &[&str] = &[super::da::generic::SHARD, super::da::statement::SHARD, super::da::document::SHARD];
    pub const INVOICES: &[&str] = &[super::da::generic::SHARD, super::da::document::SHARD];
    pub const FINANCE: &[&str] = &[super::da::generic::SHARD, super::da::receipt::SHARD, super::da::statement::SHARD, super::da::document::SHARD];
    pub const IDENTITY: &[&str] = &[super::da::identity::SHARD];
    pub const DOCUMENT: &[&str] = &[super::da::document::SHARD];
}
pub mod de {
    pub mod generic {
        pub const SHARD: &str = "010de--\tbruttosumme\n010de--\tendsumme\n010de--\tgesamt\n010de--\tgesamtbetrag\n010de--\tsumme\n010de--\tsumme brutto\n020de--\tgesamt netto\n020de--\tsumme netto\n020de--\tteilsumme\n020de--\tzwischensumme\n030de--\tmehrwertsteuer\n030de--\tmwst\n030de--\tumsatzsteuer\n070de--\trabatt\n110de--\trechnungsbetrag\n110de--\tzahlbetrag\n110de--\tzu zahlen\n150de--\tIBAN\n150de--\tKontonummer\n220de--\tKartennummer\n480de--\trechnungsnummer\n490de--\tbestell-nr\n490de--\tbestellnummer\n690de--\tabzgl zahlung\n690de--\tanzahlung\n690de--\tihre zahlung\n690de--\tzahlung\n690de--\tzahlungseingang\n710de--\tauszahlungsbetrag\n710de--\tnettobezüge\n710de--\tnettogehalt\n710de--\tnettolohn\n720de--\tbruttobezüge\n720de--\tbruttoentgelt\n720de--\tbruttolohn\n720de--\tgesamtbrutto\n730de--\tgesetzliche abzüge\n730de--\tsumme abzüge\n";
    }
    pub mod receipt {
        pub const SHARD: &str = "041de--\tbar\n041de--\tbarzahlung\n051de--\trückgeld\n051de--\twechselgeld\n061de--\ttrinkgeld\n081de--\tanzahl artikel\n551de--\tRundung\n571de--\tinkl\n581de--\tnach Rundung\n601de--\tKartenzahlung\n601de--\tmastercard\n601de--\tvisa\n621de--\tKassenbon\n651de--\tGmbH\n871de--\tautorisierung\n871de--\tautorisierungscode\n871de--\tgenehmigungsnummer\n881de--\tchip\n881de--\tkontaktlos\n";
    }
    pub mod statement {
        pub const SHARD: &str = "122de--\tkontostand\n122de--\tsaldo\n132de--\tgutschrift\n142de--\tlastschrift\n592de--\tBank\n672de--\talter kontostand\n672de--\tanfangssaldo\n672de--\tsaldo letzte abrechnung\n672de--\tvorheriger rechnungsbetrag\n672de--\tvorheriger saldo\n682de--\tabrechnungssaldo\n682de--\tendsaldo\n702de--\tmindestbetrag\n762de--\tverbrauchskosten\n862de--\tfehlgeschlagen\n";
    }
    pub mod identity {
        pub const SHARD: &str = "163de--\tKontoinhaber\n163de--\tName\n173de--\tAdresse\n173de--\tAnschrift\n183de--\tE-Mail\n193de--\tTelefon\n213de--\tGeburtsdatum\n253de--\tSteueridentifikationsnummer\n273de--\tVorname\n283de--\tNachname\n293de--\tPLZ\n293de--\tPostleitzahl\n";
    }
    pub mod document {
        pub const SHARD: &str = "094de--\tdatum\n104de--\tuhrzeit\n394de--\tFälligkeitsdatum\n394de--\tfällig am\n394de--\tzahlbar bis\n404de--\trechnungsdatum\n";
    }
    pub const RECEIPTS: &[&str] = &[super::de::generic::SHARD, super::de::receipt::SHARD, super::de::document::SHARD];
    pub const STATEMENTS: &[&str] = &[super::de::generic::SHARD, super::de::statement::SHARD, super::de::document::SHARD];
    pub const INVOICES: &[&str] = &[super::de::generic::SHARD, super::de::document::SHARD];
    pub const FINANCE: &[&str] = &[super::de::generic::SHARD, super::de::receipt::SHARD, super::de::statement::SHARD, super::de::document::SHARD];
    pub const IDENTITY: &[&str] = &[super::de::identity::SHARD];
    pub const DOCUMENT: &[&str] = &[super::de::document::SHARD];
}
pub mod en {
    pub mod generic {
        pub const SHARD: &str = "010en--\tfinal total\n010en--\tgrand total\n010en--\tgross total\n010en--\tinvoice total\n010en--\tnet total\n010en--\ttotal\n010en--\ttotal GST incl\n010en--\ttotal amount\n010en--\ttotal amt\n010en--\ttotal inc gst\n010en--\ttotal inc vat\n010en--\ttotal incl of GST\n010en--\ttotal incl tax\n010en--\ttotal includes gst\n010en--\ttotal includes gst 0\n010en--\ttotal includes gst 6\n010en--\ttotal including vat\n010en--\ttotal payable incl VAT\n010en--\ttotal sales\n020en--\tsub total\n020en--\tsubtotal\n020en--\ttotal before tax\n020en--\ttotal excluding gst\n020en--\ttotal excluding tax\n030en--\tgst\n030en--\tgst included in total\n030en--\tsales tax\n030en--\ttax\n030en--\ttax amount\n030en--\ttax total\n030en--\ttotal tax\n030en--\tvat\n070en--\tdiscount\n070en--\tsavings\n070en--\ttotal discount\n070en--\ttotal discounts\n110en--\tamount due\n110en--\tamount payable\n110en--\tbalance due\n110en--\tbalance outstanding\n110en--\tdue\n110en--\tfinal amount due\n110en--\tplease pay\n110en--\tremaining balance\n110en--\tto pay\n110en--\ttotal amount due\n110en--\ttotal amount payable\n110en--\ttotal amt payable\n110en--\ttotal due\n110en--\ttotal payable\n110en--\ttotal to pay\n150en--\tIBAN\n150en--\taccount no\n150en--\taccount number\n150en--\tbank account\n220en--\tcard number\n220en--\tcredit card number\n440en--\trouting number\n460en--\tcurrency\n460en--\tcurrency code\n480en--\tinvoice id\n480en--\tinvoice no\n480en--\tinvoice number\n490en--\tP.O. no\n490en--\tP.O. number\n490en--\tPO no\n490en--\tPO number\n490en--\torder no\n490en--\torder number\n490en--\tpurchase order no\n490en--\tpurchase order number\n500en--\ttransaction id\n500en--\ttransaction no\n500en--\ttransaction number\n690en--\tdeposit paid\n690en--\tless payments\n690en--\tpayment received\n690en--\tpayment thank you\n690en--\tpayments\n690en--\tpayments and credits\n690en--\tpayments received\n690en--\tpayments received thank you\n710en--\tnet pay\n710en--\tnet salary\n710en--\ttake home pay\n720en--\tgross earnings\n720en--\tgross pay\n720en--\tgross salary\n730en--\ttotal deductions\n910en--\taccount ending in\n910en--\taccount number ending in\n910en--\tcard ending in\n910en--\tcard number ending in\n910en--\tending in\n";
    }
    pub mod receipt {
        pub const SHARD: &str = "011en--\tamount paid\n011en--\tfinal amount\n011en--\tfor here total\n011en--\trounded amount\n011en--\ttot\n011en--\ttotal fare\n011en--\ttotal gross\n011en--\ttotal paid\n011en--\ttotal rounded\n011en--\tttl amount\n021en--\tnet sales\n021en--\tnet1 amt\n021en--\tsub total amount\n021en--\tsubttl\n031en--\trestaurant tax\n031en--\ttax amt\n031en--\ttotal tax included\n041en--\tamount tendered\n041en--\tcash\n041en--\tcash IDR\n041en--\tcash amount\n041en--\tcash paid\n041en--\tcash payment\n041en--\tcash tendered\n041en--\tcustomer paid cash\n041en--\tcustomer's payment cash\n041en--\tpay\n041en--\tpay cash\n041en--\ttendered\n051en--\tcash change\n051en--\tchange\n051en--\tchange due\n051en--\tchanged\n051en--\tcustomer change\n051en--\tyour change\n061en--\tgratuity\n061en--\ttip\n071en--\tdisc\n071en--\tdiscount amount\n071en--\ttotal disc\n081en--\titem count\n081en--\titem qty\n081en--\titems\n081en--\tqty\n081en--\ttot qty\n081en--\ttotal item\n081en--\ttotal items\n081en--\ttotal items sold\n081en--\ttotal number of items\n081en--\ttotal pcs\n081en--\ttotal qty\n081en--\ttotal quantity\n111en--\tfinal payable\n111en--\tnet amount\n111en--\tnet amt\n111en--\tnet total rounded\n111en--\trounded total\n111en--\ttotal after rounding\n111en--\ttotal amt rounded\n111en--\ttotal incl rounding\n111en--\ttotal payment\n551en--\tround off\n551en--\trounding\n551en--\trounding adjustment\n561en--\tservice\n561en--\tservice charge\n561en--\tservice chg\n561en--\tservice fee\n561en--\tsrv ch\n561en--\tsvc\n561en--\tsvc charge\n561en--\tsvc chg\n571en--\tdine in\n571en--\teat in\n571en--\tfor here\n571en--\tinc\n571en--\tincl\n571en--\tincluding\n571en--\tinclusive\n571en--\tinclusive of\n571en--\ttake away\n571en--\ttakeout\n581en--\tafter adj\n581en--\tafter adjustment\n581en--\tafter discount\n581en--\tafter rounding\n581en--\tpayable\n581en--\trounded\n601en--\tcard\n601en--\tcard paid\n601en--\tcard payment\n601en--\tcredit card\n601en--\tcredit card payment\n601en--\tdebit card\n601en--\tdebit card payment\n601en--\tmaster card\n601en--\tmastercard\n601en--\tmastercard payment\n601en--\tvisa\n601en--\tvisa card\n611en--\te-money\n611en--\te-wallet\n611en--\telectronic payment\n621en--\tcash receipt\n621en--\tpayment receipt\n621en--\treceipt\n621en--\tsales receipt\n621en--\ttax invoice\n651en--\tLLC\n651en--\tLimited\n651en--\tLtd\n871en--\tauth\n871en--\tauthorisation\n871en--\tauthorization\n881en--\tchip\n881en--\tcontactless\n881en--\tswipe\n";
    }
    pub mod statement {
        pub const SHARD: &str = "122en--\tbalance\n132en--\tcredit\n132en--\tcredits\n142en--\tdebit\n142en--\tdebits\n152en--\ta/c no\n152en--\ta/c number\n152en--\taccount no.\n152en--\tacct no\n152en--\tacct number\n162en--\taccount holder\n162en--\taccount holder name\n162en--\taccount holders name\n412en--\tbank name\n422en--\tbranch\n422en--\tbranch name\n432en--\tBIC\n432en--\tSWIFT code\n432en--\tbranch code\n432en--\tsort code\n452en--\taccount type\n452en--\tproduct name\n452en--\ttype of account\n462en--\taccount currency\n472en--\tAPR\n472en--\tannual interest rate\n472en--\tinterest rate\n522en--\tIFSC\n522en--\tIFSC code\n532en--\tMICR\n532en--\tMICR code\n592en--\tbank\n592en--\tbanking\n672en--\tbalance brought forward\n672en--\tbeginning balance\n672en--\topening balance\n672en--\tprevious balance\n672en--\tprevious statement balance\n672en--\tstarting balance\n682en--\tbalance carried forward\n682en--\tclosing balance\n682en--\tending balance\n682en--\tnew balance\n682en--\tstatement balance\n682en--\ttotal balance\n702en--\tminimum amount due\n702en--\tminimum due\n702en--\tminimum payment\n702en--\tminimum payment due\n742en--\tinflows\n742en--\ttotal credits\n742en--\ttotal deposit amount\n742en--\ttotal deposits\n742en--\ttotal incoming\n742en--\ttotal money in\n742en--\ttotal paid in\n752en--\toutflows\n752en--\ttotal debits\n752en--\ttotal money out\n752en--\ttotal outgoing\n752en--\ttotal paid out\n752en--\ttotal withdrawal amount\n752en--\ttotal withdrawals\n762en--\tcurrent charges\n762en--\tnew charges\n862en--\tfailed\n";
    }
    pub mod identity {
        pub const SHARD: &str = "163en--\tcustomer name\n163en--\temployee name\n163en--\tfull name\n163en--\tname\n163en--\tpatient name\n173en--\taddress\n173en--\tbilling address\n173en--\thome address\n173en--\tpostal address\n173en--\tshipping address\n183en--\temail\n183en--\temail address\n193en--\tcel\n193en--\tcell\n193en--\tmob\n193en--\tmobile\n193en--\tphone\n193en--\tphone number\n193en--\ttel\n193en--\ttelephone\n193en--\ttelephone number\n203en--\tAadhaar\n203en--\tAadhaar number\n203en--\tID number\n203en--\tNational Insurance number\n203en--\tPAN number\n203en--\tSSN or ITIN\n203en--\tdriver's license number\n203en--\tidentity number\n203en--\tnational id\n203en--\tnational id number\n203en--\tnational identification number\n203en--\tpersonal identity number\n213en--\tD.O.B.\n213en--\tDOB\n213en--\tbirth date\n213en--\tbirthdate\n213en--\tbirthday\n213en--\tborn\n213en--\tdate of birth\n233en--\tSSN\n233en--\tsocial security #\n233en--\tsocial security no\n233en--\tsocial security number\n233en--\tyour social security number\n253en--\tEIN\n253en--\tITIN\n253en--\tTIN\n253en--\temployer identification number\n253en--\ttax id\n253en--\ttax identification number\n253en--\ttaxpayer identification number\n263en--\tpassport number\n273en--\tfirst name\n273en--\tfirst name and middle initial\n273en--\tgiven name\n273en--\tgiven names\n283en--\tfamily name\n283en--\tlast name\n283en--\tsurname\n293en--\tZIP\n293en--\tZIP code\n293en--\tpostal code\n293en--\tpostcode\n303en--\tcity\n303en--\tcity or town\n303en--\ttown\n313en--\tprovince\n313en--\tregion\n313en--\tstate\n323en--\tcountry\n323en--\tcountry of residence\n513en--\temployee id\n513en--\temployee number\n633en--\tave\n633en--\tavenue\n633en--\tblvd\n633en--\tdrive\n633en--\thwy\n633en--\tlane\n633en--\tpkwy\n633en--\troad\n633en--\tstreet\n633en--\tsuite\n643en--\tcontact\n643en--\temailaddress\n643en--\tfax\n643en--\tgstid\n643en--\tgstno\n643en--\tgstreg\n643en--\tgstregno\n643en--\thttp\n643en--\thttps\n643en--\treg\n643en--\tregistration\n643en--\troc\n643en--\ttaxinvoice\n643en--\ttel/fax\n643en--\twebsite\n643en--\twww\n";
    }
    pub mod document {
        pub const SHARD: &str = "094en--\tdate\n094en--\ttransaction date\n104en--\ttime\n104en--\ttransaction time\n334en--\tbusiness name\n334en--\tcompany name\n334en--\temployer name\n334en--\torganisation\n334en--\torganization\n344en--\tclient id\n344en--\tcustomer id\n344en--\tcustomer no\n344en--\tcustomer number\n354en--\tdocument id\n354en--\tdocument number\n364en--\treference\n364en--\treference id\n364en--\treference no\n364en--\treference number\n374en--\tfrom date\n374en--\tperiod start\n374en--\tstart date\n384en--\tend date\n384en--\tperiod end\n384en--\tto date\n394en--\tdate due\n394en--\tdue date\n394en--\tpayment due\n394en--\tpayment due date\n404en--\tdate of issue\n404en--\tdocument date\n404en--\tinvoice date\n404en--\tissue date\n404en--\tstatement date\n544en--\tbilling period\n544en--\tperiod\n544en--\tstatement period\n664en--\tapr\n664en--\tapril\n664en--\taug\n664en--\taugust\n664en--\tdec\n664en--\tdecember\n664en--\tfeb\n664en--\tfebruary\n664en--\tjan\n664en--\tjanuary\n664en--\tjul\n664en--\tjuly\n664en--\tjun\n664en--\tjune\n664en--\tmar\n664en--\tmarch\n664en--\tmay\n664en--\tnov\n664en--\tnovember\n664en--\toct\n664en--\toctober\n664en--\tsep\n664en--\tseptember\n";
    }
    pub const RECEIPTS: &[&str] = &[super::en::generic::SHARD, super::en::receipt::SHARD, super::en::document::SHARD];
    pub const STATEMENTS: &[&str] = &[super::en::generic::SHARD, super::en::statement::SHARD, super::en::document::SHARD];
    pub const INVOICES: &[&str] = &[super::en::generic::SHARD, super::en::document::SHARD];
    pub const FINANCE: &[&str] = &[super::en::generic::SHARD, super::en::receipt::SHARD, super::en::statement::SHARD, super::en::document::SHARD];
    pub const IDENTITY: &[&str] = &[super::en::identity::SHARD];
    pub const DOCUMENT: &[&str] = &[super::en::document::SHARD];
}
pub mod en_gb {
    pub mod generic {
        pub const SHARD: &str = "030enGB\tVAT amount\n";
    }
    pub const RECEIPTS: &[&str] = &[super::en::generic::SHARD, super::en::receipt::SHARD, super::en::document::SHARD, super::en_gb::generic::SHARD];
    pub const STATEMENTS: &[&str] = &[super::en::generic::SHARD, super::en::statement::SHARD, super::en::document::SHARD, super::en_gb::generic::SHARD];
    pub const INVOICES: &[&str] = &[super::en::generic::SHARD, super::en::document::SHARD, super::en_gb::generic::SHARD];
    pub const FINANCE: &[&str] = &[super::en::generic::SHARD, super::en::receipt::SHARD, super::en::statement::SHARD, super::en::document::SHARD, super::en_gb::generic::SHARD];
    pub const IDENTITY: &[&str] = &[super::en::identity::SHARD];
    pub const DOCUMENT: &[&str] = &[super::en::document::SHARD];
}
pub mod en_my {
    pub mod receipt {
        pub const SHARD: &str = "011enMY\tnet total MYR\n011enMY\tnett total\n011enMY\trounded total\n011enMY\trounded total RM\n011enMY\ttotal MYR\n011enMY\ttotal RM\n011enMY\ttotal RM inc GST\n011enMY\ttotal RM incl of GST\n011enMY\ttotal amount RM\n011enMY\ttotal amt incl GST 6\n011enMY\ttotal incl GST\n011enMY\ttotal incl GST 06\n011enMY\ttotal incl GST 6\n011enMY\ttotal incl GST RM\n011enMY\ttotal inclusive GST\n011enMY\ttotal inclusive of GST\n011enMY\ttotal payable RM\n011enMY\ttotal sales incl GST\n011enMY\ttotal sales incl GST 6\n011enMY\ttotal sales inclusive GST 6\n011enMY\ttotal sales inclusive GST RM\n011enMY\ttotal sales inclusive of GST\n021enMY\texcluded GST subtotal RM\n021enMY\tsubtotal RM\n021enMY\ttotal excl GST\n021enMY\ttotal sales excl GST\n031enMY\tGST 6\n031enMY\tGST amount\n031enMY\ttotal GST\n031enMY\ttotal GST RM\n111enMY\tTTL ATF RND\n111enMY\tnet total RM\n111enMY\tnet total rounded MYR\n111enMY\ttotal after adj incl GST\n111enMY\ttotal payable MYR\n111enMY\ttotal rounded RM\n651enMY\tBerhad\n651enMY\tBhd\n651enMY\tSdn\n";
    }
    pub mod identity {
        pub const SHARD: &str = "633enMY\tbandar\n633enMY\tbangunan\n633enMY\tbatu\n633enMY\tblock\n633enMY\tblok\n633enMY\tdataran\n633enMY\tfloor\n633enMY\tjalan\n633enMY\tjln\n633enMY\tkawasan\n633enMY\tkm\n633enMY\tlebuhraya\n633enMY\tlevel\n633enMY\tlorong\n633enMY\tlot\n633enMY\toff\n633enMY\tpersiaran\n633enMY\ttaman\n633enMY\ttingkat\n633enMY\ttmn\n";
    }
    pub const RECEIPTS: &[&str] = &[super::en::generic::SHARD, super::en::receipt::SHARD, super::en::document::SHARD, super::en_my::receipt::SHARD];
    pub const STATEMENTS: &[&str] = &[super::en::generic::SHARD, super::en::statement::SHARD, super::en::document::SHARD];
    pub const INVOICES: &[&str] = &[super::en::generic::SHARD, super::en::document::SHARD];
    pub const FINANCE: &[&str] = &[super::en::generic::SHARD, super::en::receipt::SHARD, super::en::statement::SHARD, super::en::document::SHARD, super::en_my::receipt::SHARD];
    pub const IDENTITY: &[&str] = &[super::en::identity::SHARD, super::en_my::identity::SHARD];
    pub const DOCUMENT: &[&str] = &[super::en::document::SHARD];
}
pub mod en_us {
    pub mod generic {
        pub const SHARD: &str = "010enUS\torder total\n030enUS\tlocal tax\n030enUS\tstate tax\n";
    }
    pub const RECEIPTS: &[&str] = &[super::en::generic::SHARD, super::en::receipt::SHARD, super::en::document::SHARD, super::en_us::generic::SHARD];
    pub const STATEMENTS: &[&str] = &[super::en::generic::SHARD, super::en::statement::SHARD, super::en::document::SHARD, super::en_us::generic::SHARD];
    pub const INVOICES: &[&str] = &[super::en::generic::SHARD, super::en::document::SHARD, super::en_us::generic::SHARD];
    pub const FINANCE: &[&str] = &[super::en::generic::SHARD, super::en::receipt::SHARD, super::en::statement::SHARD, super::en::document::SHARD, super::en_us::generic::SHARD];
    pub const IDENTITY: &[&str] = &[super::en::identity::SHARD];
    pub const DOCUMENT: &[&str] = &[super::en::document::SHARD];
}
pub mod es {
    pub mod generic {
        pub const SHARD: &str = "010es--\timporte total\n010es--\ttotal\n010es--\ttotal venta\n020es--\tbase imponible\n020es--\timporte neto\n020es--\tsubtotal\n030es--\timpuesto\n030es--\tiva\n030es--\ttotal iva\n070es--\tdescuento\n110es--\timporte a pagar\n110es--\timporte total a pagar\n110es--\tpendiente de pago\n110es--\tsaldo pendiente\n110es--\ttotal a pagar\n150es--\tCLABE\n150es--\tIBAN\n150es--\tnúmero de cuenta\n220es--\tnúmero de tarjeta\n480es--\tfolio de factura\n480es--\tnº de factura\n480es--\tnúmero de factura\n490es--\tfolio de pedido\n490es--\tn.º de orden\n490es--\tnº de pedido\n490es--\tnúmero de orden de compra\n490es--\tnúmero de pedido\n490es--\torden de compra no\n690es--\timporte pagado\n690es--\tpagado\n690es--\tpago recibido\n690es--\tsus pagos\n690es--\ttotal pagado\n710es--\tlíquido a percibir\n710es--\tsalario neto\n710es--\tsueldo neto\n720es--\tsalario bruto\n720es--\tsueldo bruto\n720es--\ttotal devengado\n730es--\ttotal a deducir\n730es--\ttotal deducciones\n910es--\tcon terminación\n910es--\tcuenta con terminación\n910es--\tcuenta terminada en\n910es--\ttarjeta con terminación\n910es--\ttarjeta terminada en\n910es--\tterminada en\n910es--\tterminado en\n";
    }
    pub mod receipt {
        pub const SHARD: &str = "041es--\tefectivo\n051es--\tcambio\n051es--\tvuelto\n061es--\tpropina\n081es--\tarticulos comprados\n081es--\tartículos comprados\n081es--\ttotal artículos\n551es--\tredondeo\n561es--\tcargo por servicio\n571es--\tincl\n571es--\tincluido\n581es--\ttras redondeo\n601es--\tmastercard\n601es--\tpago con tarjeta\n601es--\tvisa\n621es--\trecibo\n871es--\taut\n871es--\tautorizacion\n871es--\tautorización\n881es--\tchip\n881es--\tsin contacto\n";
    }
    pub mod statement {
        pub const SHARD: &str = "122es--\tsaldo\n132es--\tcrédito\n142es--\tdébito\n592es--\tbanco\n672es--\tsaldo anterior\n672es--\tsaldo inicial\n682es--\tsaldo actual\n682es--\tsaldo final\n682es--\tsaldo total\n702es--\tpago mínimo\n742es--\ttotal abonos\n752es--\ttotal cargos\n762es--\tcargos actuales\n862es--\tfallida\n862es--\tfallido\n";
    }
    pub mod identity {
        pub const SHARD: &str = "163es--\tnombre\n163es--\tnombre completo\n173es--\tdirección\n173es--\tdomicilio\n183es--\tcorreo electrónico\n193es--\tcel\n193es--\tcelular\n193es--\ttel\n193es--\tteléfono\n203es--\tDNI\n203es--\tINE\n203es--\tNIE\n203es--\tcédula de identidad\n203es--\tnúmero de identificación\n213es--\tcumpleaños\n213es--\tfecha de nacimiento\n213es--\tfecha nacimiento\n233es--\tnúmero de seguro social\n243es--\tCURP\n243es--\tclave única de registro de población\n253es--\tCUIT\n253es--\tNIF\n253es--\tRFC\n253es--\tRUT\n253es--\tregistro federal de contribuyentes\n263es--\tnúmero de pasaporte\n273es--\tnombres\n283es--\tapellido materno\n283es--\tapellido paterno\n283es--\tapellidos\n293es--\tcódigo postal\n303es--\tciudad\n323es--\tpaís\n633es--\tavenida\n633es--\tcalle\n";
    }
    pub mod document {
        pub const SHARD: &str = "094es--\tfecha\n104es--\thora\n394es--\tfecha de vencimiento\n394es--\tvencimiento\n404es--\tfecha de emisión\n404es--\tfecha de factura\n664es--\tabr\n664es--\tago\n664es--\tdic\n664es--\tene\n664es--\tfeb\n664es--\tjul\n664es--\tjun\n664es--\tmar\n664es--\tmay\n664es--\tnov\n664es--\toct\n664es--\tsep\n";
    }
    pub const RECEIPTS: &[&str] = &[super::es::generic::SHARD, super::es::receipt::SHARD, super::es::document::SHARD];
    pub const STATEMENTS: &[&str] = &[super::es::generic::SHARD, super::es::statement::SHARD, super::es::document::SHARD];
    pub const INVOICES: &[&str] = &[super::es::generic::SHARD, super::es::document::SHARD];
    pub const FINANCE: &[&str] = &[super::es::generic::SHARD, super::es::receipt::SHARD, super::es::statement::SHARD, super::es::document::SHARD];
    pub const IDENTITY: &[&str] = &[super::es::identity::SHARD];
    pub const DOCUMENT: &[&str] = &[super::es::document::SHARD];
}
pub mod es_mx {
    pub mod generic {
        pub const SHARD: &str = "030esMX\tiva trasladado\n";
    }
    pub const RECEIPTS: &[&str] = &[super::es::generic::SHARD, super::es::receipt::SHARD, super::es::document::SHARD, super::es_mx::generic::SHARD];
    pub const STATEMENTS: &[&str] = &[super::es::generic::SHARD, super::es::statement::SHARD, super::es::document::SHARD, super::es_mx::generic::SHARD];
    pub const INVOICES: &[&str] = &[super::es::generic::SHARD, super::es::document::SHARD, super::es_mx::generic::SHARD];
    pub const FINANCE: &[&str] = &[super::es::generic::SHARD, super::es::receipt::SHARD, super::es::statement::SHARD, super::es::document::SHARD, super::es_mx::generic::SHARD];
    pub const IDENTITY: &[&str] = &[super::es::identity::SHARD];
    pub const DOCUMENT: &[&str] = &[super::es::document::SHARD];
}
pub mod fi {
    pub mod generic {
        pub const SHARD: &str = "010fi--\tlaskun summa\n010fi--\tloppusumma\n010fi--\tsumma\n010fi--\tverollinen yhteensä\n010fi--\tyhteensä\n010fi--\tyhteensä sis alv\n020fi--\tveroton hinta\n020fi--\tveroton yhteensä\n020fi--\tvälisumma\n030fi--\talv\n030fi--\talv yhteensä\n030fi--\tarvonlisävero\n030fi--\tvero\n070fi--\talennus\n110fi--\tavoin saldo\n110fi--\tjäljellä maksettavaa\n110fi--\tmaksettava\n110fi--\tmaksettava yhteensä\n110fi--\tmaksettavaa\n150fi--\tIBAN\n150fi--\ttilinumero\n220fi--\tkorttinumero\n480fi--\tlaskun numero\n490fi--\tostotilausnumero\n490fi--\ttilausnro\n490fi--\ttilausnumero\n690fi--\tennakkomaksu\n690fi--\tsaatu maksu\n690fi--\tsuoritettu\n710fi--\tnettopalkka\n720fi--\tbruttopalkka\n730fi--\tvähennykset yhteensä\n";
    }
    pub mod receipt {
        pub const SHARD: &str = "031fi--\tsis. alv\n031fi--\tsisältää alv\n041fi--\tkäteinen\n041fi--\tkäteisellä\n051fi--\tvaihtoraha\n061fi--\tjuomaraha\n081fi--\ttuotteita\n551fi--\tpyöristys\n561fi--\tpalvelumaksu\n571fi--\tsis\n571fi--\tsisältää\n581fi--\tpyöristyksen jälkeen\n601fi--\tkortilla\n601fi--\tkorttimaksu\n601fi--\tmaksettu kortilla\n601fi--\tmastercard\n601fi--\tpankkikortti\n601fi--\tvisa\n621fi--\tkuitti\n621fi--\tostokuitti\n651fi--\tOy\n871fi--\tvarmennus\n871fi--\tvarmennuskoodi\n881fi--\tchip\n881fi--\tlähimaksu\n881fi--\tsiru\n";
    }
    pub mod statement {
        pub const SHARD: &str = "122fi--\tsaldo\n132fi--\tkredit\n142fi--\tdebet\n592fi--\tpankki\n672fi--\talkusaldo\n672fi--\tedellinen lasku\n672fi--\tedellinen saldo\n682fi--\tloppusaldo\n682fi--\tsaldo lopussa\n702fi--\tvähimmäismaksu\n742fi--\tpanot yhteensä\n752fi--\totot yhteensä\n862fi--\tepäonnistui\n";
    }
    pub mod identity {
        pub const SHARD: &str = "163fi--\tasiakkaan nimi\n163fi--\tnimi\n163fi--\ttilinomistaja\n173fi--\tlaskutusosoite\n173fi--\tosoite\n173fi--\tpostiosoite\n183fi--\tsähköposti\n193fi--\tpuh\n193fi--\tpuhelin\n193fi--\tpuhelinnumero\n193fi--\ttel\n203fi--\tHETU\n203fi--\thenkilötunnus\n213fi--\tsyntymäaika\n213fi--\tsyntymäpäivä\n273fi--\tetunimi\n283fi--\tsukunimi\n293fi--\tpostinumero\n";
    }
    pub mod document {
        pub const SHARD: &str = "094fi--\tostopäivä\n094fi--\tpvm\n094fi--\tpäivämäärä\n104fi--\taika\n104fi--\tkellonaika\n394fi--\teräpäivä\n394fi--\terääntymispäivä\n404fi--\tlaskun päiväys\n404fi--\tlaskupäivä\n664fi--\telo\n664fi--\theinä\n664fi--\thelmi\n664fi--\thuhti\n664fi--\tjoulu\n664fi--\tkesä\n664fi--\tloka\n664fi--\tmaalis\n664fi--\tmarras\n664fi--\tsyys\n664fi--\ttammi\n664fi--\ttouko\n";
    }
    pub const RECEIPTS: &[&str] = &[super::fi::generic::SHARD, super::fi::receipt::SHARD, super::fi::document::SHARD];
    pub const STATEMENTS: &[&str] = &[super::fi::generic::SHARD, super::fi::statement::SHARD, super::fi::document::SHARD];
    pub const INVOICES: &[&str] = &[super::fi::generic::SHARD, super::fi::document::SHARD];
    pub const FINANCE: &[&str] = &[super::fi::generic::SHARD, super::fi::receipt::SHARD, super::fi::statement::SHARD, super::fi::document::SHARD];
    pub const IDENTITY: &[&str] = &[super::fi::identity::SHARD];
    pub const DOCUMENT: &[&str] = &[super::fi::document::SHARD];
}
pub mod fr {
    pub mod generic {
        pub const SHARD: &str = "010fr--\tmontant total\n010fr--\tmontant ttc\n010fr--\ttotal\n010fr--\ttotal ttc\n020fr--\tsous-total\n020fr--\ttotal ht\n030fr--\ttaxe\n030fr--\ttotal tva\n030fr--\ttva\n070fr--\tremise\n110fr--\tnet à payer\n110fr--\treste à payer\n110fr--\ttotal à payer\n110fr--\tà payer\n150fr--\tIBAN\n150fr--\tnuméro de compte\n220fr--\tnuméro de carte\n480fr--\tnuméro de facture\n480fr--\tn° de facture\n490fr--\tnuméro de commande\n490fr--\tn° de bon de commande\n490fr--\tn° de commande\n690fr--\tacompte versé\n690fr--\tmontant payé\n690fr--\tpaiements reçus\n690fr--\trèglements reçus\n710fr--\tnet à payer avant impôt\n720fr--\tsalaire brut\n";
    }
    pub mod receipt {
        pub const SHARD: &str = "041fr--\tespèces\n051fr--\tmonnaie\n051fr--\tmonnaie rendue\n061fr--\tpourboire\n081fr--\tnombre articles\n551fr--\tarrondi\n561fr--\tfrais de service\n571fr--\tinclus\n601fr--\tcarte bancaire\n601fr--\tmastercard\n601fr--\tvisa\n621fr--\treçu\n871fr--\tautorisation\n881fr--\tpuce\n881fr--\tsans contact\n";
    }
    pub mod statement {
        pub const SHARD: &str = "122fr--\tsolde\n132fr--\tcrédit\n142fr--\tdébit\n592fr--\tbanque\n672fr--\tancien solde\n672fr--\tsolde antérieur\n672fr--\tsolde initial\n672fr--\tsolde précédent\n682fr--\tnouveau solde\n682fr--\tsolde de clôture\n682fr--\tsolde du relevé\n682fr--\tsolde final\n702fr--\tpaiement minimum\n742fr--\ttotal crédit\n742fr--\ttotal crédits\n742fr--\ttotal des crédits\n752fr--\ttotal des débits\n752fr--\ttotal débit\n752fr--\ttotal débits\n762fr--\tfrais actuels\n862fr--\téchoué\n";
    }
    pub mod identity {
        pub const SHARD: &str = "163fr--\tnom\n163fr--\tnom complet\n173fr--\tadresse\n183fr--\tcourriel\n193fr--\tmob\n193fr--\ttel\n193fr--\ttél\n193fr--\ttéléphone\n203fr--\tnuméro de sécurité sociale\n213fr--\tdate de naissance\n273fr--\tprénom\n283fr--\tnom de famille\n293fr--\tcode postal\n";
    }
    pub mod document {
        pub const SHARD: &str = "094fr--\tdate\n104fr--\theure\n394fr--\tdate d'échéance\n394fr--\tà payer avant le\n404fr--\tdate d'émission\n404fr--\tdate de facture\n404fr--\tdate du relevé\n";
    }
    pub const RECEIPTS: &[&str] = &[super::fr::generic::SHARD, super::fr::receipt::SHARD, super::fr::document::SHARD];
    pub const STATEMENTS: &[&str] = &[super::fr::generic::SHARD, super::fr::statement::SHARD, super::fr::document::SHARD];
    pub const INVOICES: &[&str] = &[super::fr::generic::SHARD, super::fr::document::SHARD];
    pub const FINANCE: &[&str] = &[super::fr::generic::SHARD, super::fr::receipt::SHARD, super::fr::statement::SHARD, super::fr::document::SHARD];
    pub const IDENTITY: &[&str] = &[super::fr::identity::SHARD];
    pub const DOCUMENT: &[&str] = &[super::fr::document::SHARD];
}
pub mod hi {
    pub mod generic {
        pub const SHARD: &str = "010hi--\tकुल\n010hi--\tकुल राशि\n020hi--\tउप योग\n030hi--\tकर\n070hi--\tछूट\n110hi--\tदेय राशि\n150hi--\tखाता संख्या\n220hi--\tकार्ड नंबर\n";
    }
    pub mod receipt {
        pub const SHARD: &str = "041hi--\tनकद\n051hi--\tशेष\n061hi--\tटिप\n081hi--\tमात्रा\n621hi--\tरसीद\n";
    }
    pub mod statement {
        pub const SHARD: &str = "122hi--\tशेष राशि\n132hi--\tजमा\n142hi--\tनामे\n";
    }
    pub mod identity {
        pub const SHARD: &str = "163hi--\tनाम\n173hi--\tपता\n183hi--\tईमेल\n193hi--\tफ़ोन\n203hi--\tआधार संख्या\n213hi--\tजन्म तिथि\n";
    }
    pub mod document {
        pub const SHARD: &str = "094hi--\tदिनांक\n104hi--\tसमय\n";
    }
    pub const RECEIPTS: &[&str] = &[super::hi::generic::SHARD, super::hi::receipt::SHARD, super::hi::document::SHARD];
    pub const STATEMENTS: &[&str] = &[super::hi::generic::SHARD, super::hi::statement::SHARD, super::hi::document::SHARD];
    pub const INVOICES: &[&str] = &[super::hi::generic::SHARD, super::hi::document::SHARD];
    pub const FINANCE: &[&str] = &[super::hi::generic::SHARD, super::hi::receipt::SHARD, super::hi::statement::SHARD, super::hi::document::SHARD];
    pub const IDENTITY: &[&str] = &[super::hi::identity::SHARD];
    pub const DOCUMENT: &[&str] = &[super::hi::document::SHARD];
}
pub mod id {
    pub mod generic {
        pub const SHARD: &str = "010id--\tjumlah\n010id--\ttotal\n010id--\ttotal belanja\n020id--\tsubtotal\n030id--\tpajak\n030id--\tpb1\n030id--\tppn\n070id--\tdiskon\n110id--\ttotal bayar\n150id--\tnomor rekening\n220id--\tnomor kartu\n";
    }
    pub mod receipt {
        pub const SHARD: &str = "031id--\tp.rest\n031id--\tp.resto\n031id--\tpajak resto\n031id--\tpajak restoran\n031id--\tpb 1\n031id--\tppn resto\n041id--\tbayar\n041id--\tbayar tunai\n041id--\ttunai\n041id--\ttunai rp\n041id--\tuang bayar\n041id--\tuang tunai\n051id--\tkembali\n051id--\tkembalian\n051id--\ttotal kembalian\n061id--\ttip\n071id--\tpotongan\n081id--\tjml item\n081id--\tjumlah barang\n081id--\tjumlah item\n081id--\tjumlah qty\n081id--\ttotal barang\n551id--\tpembulatan\n561id--\tbiaya layanan\n561id--\tservis\n601id--\tbca\n601id--\tbca card\n601id--\tdebit bca\n601id--\tdebit card\n601id--\tedc\n601id--\tkartu\n601id--\tkartu bca\n601id--\tkartu debet\n601id--\tkartu debit\n601id--\tkartu kredit\n601id--\tkredit card\n601id--\tmastercard\n601id--\tnon tunai\n601id--\tvisa\n601id--\tvisa master\n601id--\tvisa/master\n611id--\tgo-pay\n611id--\tgo-pay static qr\n611id--\tgopay\n611id--\tovo\n611id--\tqris\n611id--\tuang elektronik\n621id--\tstruk\n871id--\totorisasi\n881id--\tchip\n881id--\tnirsentuh\n";
    }
    pub mod statement {
        pub const SHARD: &str = "122id--\tsaldo\n132id--\tkredit\n142id--\tdebit\n";
    }
    pub mod identity {
        pub const SHARD: &str = "163id--\tnama\n173id--\talamat\n183id--\tsurel\n193id--\ttelepon\n203id--\tNIK\n213id--\ttanggal lahir\n633id--\tjalan\n633id--\tjl\n";
    }
    pub mod document {
        pub const SHARD: &str = "094id--\ttanggal\n104id--\tjam\n104id--\twaktu\n664id--\tagu\n664id--\tapr\n664id--\tdes\n664id--\tfeb\n664id--\tjan\n664id--\tjul\n664id--\tjun\n664id--\tmar\n664id--\tmei\n664id--\tnov\n664id--\tokt\n664id--\tsep\n";
    }
    pub const RECEIPTS: &[&str] = &[super::id::generic::SHARD, super::id::receipt::SHARD, super::id::document::SHARD];
    pub const STATEMENTS: &[&str] = &[super::id::generic::SHARD, super::id::statement::SHARD, super::id::document::SHARD];
    pub const INVOICES: &[&str] = &[super::id::generic::SHARD, super::id::document::SHARD];
    pub const FINANCE: &[&str] = &[super::id::generic::SHARD, super::id::receipt::SHARD, super::id::statement::SHARD, super::id::document::SHARD];
    pub const IDENTITY: &[&str] = &[super::id::identity::SHARD];
    pub const DOCUMENT: &[&str] = &[super::id::document::SHARD];
}
pub mod is {
    pub mod generic {
        pub const SHARD: &str = "010is--\talls\n010is--\tsamtals\n020is--\tmillisamtala\n030is--\tvirðisaukaskattur\n030is--\tvsk\n070is--\tafsláttur\n110is--\ttil greiðslu\n150is--\tIBAN\n150is--\treikningsnúmer\n220is--\tkortanúmer\n490is--\tpöntunarnúmer\n";
    }
    pub mod receipt {
        pub const SHARD: &str = "041is--\treiðufé\n051is--\ttil baka\n061is--\tþjórfé\n081is--\tfjöldi vara\n551is--\tnámundun\n601is--\tmastercard\n601is--\tvisa\n621is--\tkvittun\n871is--\theimild\n871is--\theimildarnúmer\n881is--\tflaga\n881is--\tsnertilaust\n";
    }
    pub mod statement {
        pub const SHARD: &str = "122is--\tstaða\n132is--\tkredit\n142is--\tdebet\n";
    }
    pub mod identity {
        pub const SHARD: &str = "163is--\tnafn\n173is--\theimilisfang\n183is--\tnetfang\n193is--\tsími\n203is--\tkennitala\n213is--\tfæðingardagur\n293is--\tpóstnúmer\n";
    }
    pub mod document {
        pub const SHARD: &str = "094is--\tdagsetning\n104is--\ttími\n";
    }
    pub const RECEIPTS: &[&str] = &[super::is::generic::SHARD, super::is::receipt::SHARD, super::is::document::SHARD];
    pub const STATEMENTS: &[&str] = &[super::is::generic::SHARD, super::is::statement::SHARD, super::is::document::SHARD];
    pub const INVOICES: &[&str] = &[super::is::generic::SHARD, super::is::document::SHARD];
    pub const FINANCE: &[&str] = &[super::is::generic::SHARD, super::is::receipt::SHARD, super::is::statement::SHARD, super::is::document::SHARD];
    pub const IDENTITY: &[&str] = &[super::is::identity::SHARD];
    pub const DOCUMENT: &[&str] = &[super::is::document::SHARD];
}
pub mod it {
    pub mod generic {
        pub const SHARD: &str = "010it--\ttotale\n010it--\ttotale documento\n020it--\tsubtotale\n020it--\ttotale parziale\n030it--\tiva\n030it--\ttotale iva\n070it--\tsconto\n110it--\tda pagare\n150it--\tIBAN\n150it--\tnumero di conto\n220it--\tnumero carta\n490it--\tnumero d'ordine\n490it--\tnumero ordine\n";
    }
    pub mod receipt {
        pub const SHARD: &str = "041it--\tcontanti\n051it--\tresto\n061it--\tmancia\n081it--\tnumero articoli\n601it--\tmastercard\n601it--\tvisa\n621it--\tscontrino\n871it--\tautorizzazione\n881it--\tchip\n881it--\tcontactless\n";
    }
    pub mod statement {
        pub const SHARD: &str = "122it--\tsaldo\n132it--\tcredito\n142it--\tdebito\n862it--\tfallita\n";
    }
    pub mod identity {
        pub const SHARD: &str = "163it--\tnome\n173it--\tindirizzo\n183it--\temail\n193it--\ttelefono\n213it--\tdata di nascita\n253it--\tcodice fiscale\n";
    }
    pub mod document {
        pub const SHARD: &str = "094it--\tdata\n104it--\tora\n";
    }
    pub const RECEIPTS: &[&str] = &[super::it::generic::SHARD, super::it::receipt::SHARD, super::it::document::SHARD];
    pub const STATEMENTS: &[&str] = &[super::it::generic::SHARD, super::it::statement::SHARD, super::it::document::SHARD];
    pub const INVOICES: &[&str] = &[super::it::generic::SHARD, super::it::document::SHARD];
    pub const FINANCE: &[&str] = &[super::it::generic::SHARD, super::it::receipt::SHARD, super::it::statement::SHARD, super::it::document::SHARD];
    pub const IDENTITY: &[&str] = &[super::it::identity::SHARD];
    pub const DOCUMENT: &[&str] = &[super::it::document::SHARD];
}
pub mod ja {
    pub mod generic {
        pub const SHARD: &str = "010ja--\t合計\n010ja--\t総合計\n020ja--\t小計\n020ja--\t税抜合計\n030ja--\t消費税\n030ja--\t消費税等\n030ja--\t税額\n070ja--\t値引\n110ja--\tお支払額\n110ja--\tご請求金額\n110ja--\t未払残高\n150ja--\t口座番号\n220ja--\tカード番号\n480ja--\t請求書番号\n490ja--\t注文番号\n490ja--\t発注番号\n690ja--\tご入金額\n690ja--\t前受金\n690ja--\t振込金額\n710ja--\t差引支給額\n720ja--\t総支給額\n730ja--\t控除合計\n";
    }
    pub mod receipt {
        pub const SHARD: &str = "041ja--\t現金\n051ja--\tおつり\n051ja--\tお釣り\n061ja--\tチップ\n081ja--\t点数\n601ja--\tmastercard\n601ja--\tvisa\n621ja--\tレシート\n871ja--\t承認コード\n871ja--\t承認番号\n881ja--\tICチップ\n881ja--\tタッチ決済\n";
    }
    pub mod statement {
        pub const SHARD: &str = "122ja--\t残高\n132ja--\t貸方\n142ja--\t借方\n672ja--\t前回請求額\n682ja--\t最終残高\n762ja--\t当月料金\n";
    }
    pub mod identity {
        pub const SHARD: &str = "163ja--\t氏名\n173ja--\t住所\n183ja--\tメールアドレス\n193ja--\t電話番号\n203ja--\t個人番号\n213ja--\t生年月日\n";
    }
    pub mod document {
        pub const SHARD: &str = "094ja--\t日付\n104ja--\t時刻\n394ja--\t支払期日\n404ja--\t発行日\n404ja--\t請求日\n";
    }
    pub const RECEIPTS: &[&str] = &[super::ja::generic::SHARD, super::ja::receipt::SHARD, super::ja::document::SHARD];
    pub const STATEMENTS: &[&str] = &[super::ja::generic::SHARD, super::ja::statement::SHARD, super::ja::document::SHARD];
    pub const INVOICES: &[&str] = &[super::ja::generic::SHARD, super::ja::document::SHARD];
    pub const FINANCE: &[&str] = &[super::ja::generic::SHARD, super::ja::receipt::SHARD, super::ja::statement::SHARD, super::ja::document::SHARD];
    pub const IDENTITY: &[&str] = &[super::ja::identity::SHARD];
    pub const DOCUMENT: &[&str] = &[super::ja::document::SHARD];
}
pub mod ko {
    pub mod generic {
        pub const SHARD: &str = "010ko--\t총액\n010ko--\t합계\n020ko--\t소계\n030ko--\t부가세\n070ko--\t할인\n110ko--\t결제금액\n150ko--\t계좌번호\n220ko--\t카드번호\n490ko--\t발주 번호\n490ko--\t발주번호\n490ko--\t주문번호\n";
    }
    pub mod receipt {
        pub const SHARD: &str = "041ko--\t현금\n051ko--\t거스름돈\n061ko--\t팁\n081ko--\t수량\n601ko--\tmastercard\n601ko--\tvisa\n621ko--\t영수증\n871ko--\t승인번호\n871ko--\t승인코드\n881ko--\tIC칩\n881ko--\t비접촉\n";
    }
    pub mod statement {
        pub const SHARD: &str = "122ko--\t잔액\n132ko--\t입금\n142ko--\t출금\n";
    }
    pub mod identity {
        pub const SHARD: &str = "163ko--\t성명\n173ko--\t주소\n183ko--\t이메일\n193ko--\t전화번호\n203ko--\t주민등록번호\n213ko--\t생년월일\n";
    }
    pub mod document {
        pub const SHARD: &str = "094ko--\t날짜\n104ko--\t시간\n";
    }
    pub const RECEIPTS: &[&str] = &[super::ko::generic::SHARD, super::ko::receipt::SHARD, super::ko::document::SHARD];
    pub const STATEMENTS: &[&str] = &[super::ko::generic::SHARD, super::ko::statement::SHARD, super::ko::document::SHARD];
    pub const INVOICES: &[&str] = &[super::ko::generic::SHARD, super::ko::document::SHARD];
    pub const FINANCE: &[&str] = &[super::ko::generic::SHARD, super::ko::receipt::SHARD, super::ko::statement::SHARD, super::ko::document::SHARD];
    pub const IDENTITY: &[&str] = &[super::ko::identity::SHARD];
    pub const DOCUMENT: &[&str] = &[super::ko::document::SHARD];
}
pub mod ms {
    pub mod generic {
        pub const SHARD: &str = "010ms--\tjumlah\n010ms--\tjumlah besar\n020ms--\tjumlah kecil\n030ms--\tcukai\n030ms--\tsst\n070ms--\tdiskaun\n110ms--\tjumlah perlu dibayar\n150ms--\tnombor akaun\n220ms--\tnombor kad\n";
    }
    pub mod receipt {
        pub const SHARD: &str = "041ms--\ttunai\n051ms--\tbaki tunai\n061ms--\ttip\n081ms--\tjumlah barang\n601ms--\tmastercard\n601ms--\tvisa\n621ms--\tresit\n871ms--\tkelulusan\n881ms--\tcip\n881ms--\ttanpa sentuh\n";
    }
    pub mod statement {
        pub const SHARD: &str = "122ms--\tbaki\n132ms--\tkredit\n142ms--\tdebit\n";
    }
    pub mod identity {
        pub const SHARD: &str = "163ms--\tnama\n173ms--\talamat\n183ms--\te-mel\n193ms--\ttelefon\n203ms--\tnombor kad pengenalan\n213ms--\ttarikh lahir\n633ms--\tbandar\n633ms--\tbangunan\n633ms--\tbatu\n633ms--\tblok\n633ms--\tdataran\n633ms--\tjalan\n633ms--\tjln\n633ms--\tlebuhraya\n633ms--\tlorong\n633ms--\tlot\n633ms--\tpersiaran\n633ms--\ttaman\n633ms--\ttingkat\n633ms--\ttmn\n";
    }
    pub mod document {
        pub const SHARD: &str = "094ms--\ttarikh\n104ms--\tmasa\n";
    }
    pub const RECEIPTS: &[&str] = &[super::ms::generic::SHARD, super::ms::receipt::SHARD, super::ms::document::SHARD];
    pub const STATEMENTS: &[&str] = &[super::ms::generic::SHARD, super::ms::statement::SHARD, super::ms::document::SHARD];
    pub const INVOICES: &[&str] = &[super::ms::generic::SHARD, super::ms::document::SHARD];
    pub const FINANCE: &[&str] = &[super::ms::generic::SHARD, super::ms::receipt::SHARD, super::ms::statement::SHARD, super::ms::document::SHARD];
    pub const IDENTITY: &[&str] = &[super::ms::identity::SHARD];
    pub const DOCUMENT: &[&str] = &[super::ms::document::SHARD];
}
pub mod nb {
    pub mod generic {
        pub const SHARD: &str = "010nb--\tsum\n010nb--\tsum inkl mva\n010nb--\tsum totalt\n010nb--\ttotalt\n010nb--\ttotalt inkl mva\n020nb--\tdelsum\n020nb--\tsum eks mva\n030nb--\therav mva\n030nb--\tmva\n030nb--\ttotal mva\n070nb--\trabatt\n110nb--\ttil betaling\n110nb--\ttotalt å betale\n110nb--\tå betale\n150nb--\tIBAN\n150nb--\tkontonummer\n220nb--\tkortnummer\n480nb--\tfakturanummer\n490nb--\tbestillingsnummer\n490nb--\tordrenummer\n690nb--\tinnbetaling\n710nb--\tnettolønn\n720nb--\tbruttolønn\n";
    }
    pub mod receipt {
        pub const SHARD: &str = "041nb--\tkontant\n041nb--\tkontanter\n051nb--\ttilbake\n051nb--\tveksel\n061nb--\tdriks\n061nb--\ttips\n081nb--\tantall varer\n551nb--\tavrunding\n561nb--\tserviceavgift\n571nb--\tinkl\n581nb--\tetter avrunding\n601nb--\tbankkort\n601nb--\tbetalt med kort\n601nb--\tkortbetaling\n601nb--\tmastercard\n601nb--\tvisa\n621nb--\tkjøpskvittering\n621nb--\tkvittering\n651nb--\tAS\n871nb--\tautorisasjon\n871nb--\tautorisasjonskode\n881nb--\tchip\n881nb--\tkontaktløs\n881nb--\tkontaktløst\n";
    }
    pub mod statement {
        pub const SHARD: &str = "122nb--\tsaldo\n132nb--\tkredit\n142nb--\tdebet\n592nb--\tbank\n672nb--\tinngående saldo\n682nb--\tutgående saldo\n702nb--\tminstebeløp\n862nb--\tmislyktes\n";
    }
    pub mod identity {
        pub const SHARD: &str = "163nb--\tkundenavn\n163nb--\tnavn\n173nb--\tadresse\n173nb--\tfakturaadresse\n183nb--\te-post\n193nb--\tmob\n193nb--\ttel\n193nb--\ttelefon\n193nb--\ttelefonnummer\n203nb--\tD-nummer\n203nb--\tfødselsnummer\n213nb--\tfødselsdato\n273nb--\tfornavn\n283nb--\tetternavn\n293nb--\tpostnummer\n";
    }
    pub mod document {
        pub const SHARD: &str = "094nb--\tdato\n094nb--\tkjøpsdato\n104nb--\tklokkeslett\n104nb--\ttid\n394nb--\tforfallsdato\n404nb--\tfakturadato\n664nb--\tapr\n664nb--\taug\n664nb--\tdes\n664nb--\tfeb\n664nb--\tjan\n664nb--\tjul\n664nb--\tjun\n664nb--\tmai\n664nb--\tmar\n664nb--\tnov\n664nb--\tokt\n664nb--\tsep\n";
    }
    pub const RECEIPTS: &[&str] = &[super::nb::generic::SHARD, super::nb::receipt::SHARD, super::nb::document::SHARD];
    pub const STATEMENTS: &[&str] = &[super::nb::generic::SHARD, super::nb::statement::SHARD, super::nb::document::SHARD];
    pub const INVOICES: &[&str] = &[super::nb::generic::SHARD, super::nb::document::SHARD];
    pub const FINANCE: &[&str] = &[super::nb::generic::SHARD, super::nb::receipt::SHARD, super::nb::statement::SHARD, super::nb::document::SHARD];
    pub const IDENTITY: &[&str] = &[super::nb::identity::SHARD];
    pub const DOCUMENT: &[&str] = &[super::nb::document::SHARD];
}
pub mod nl {
    pub mod generic {
        pub const SHARD: &str = "010nl--\ttotaal\n010nl--\ttotaalbedrag\n020nl--\tsubtotaal\n030nl--\tbtw\n030nl--\ttotaal btw\n070nl--\tkorting\n110nl--\tte betalen\n150nl--\tIBAN\n150nl--\trekeningnummer\n220nl--\tkaartnummer\n490nl--\tbestelnummer\n490nl--\tordernummer\n";
    }
    pub mod receipt {
        pub const SHARD: &str = "041nl--\tcontant\n051nl--\twisselgeld\n061nl--\tfooi\n081nl--\taantal artikelen\n601nl--\tmastercard\n601nl--\tvisa\n621nl--\tkassabon\n871nl--\tautorisatie\n871nl--\tautorisatiecode\n881nl--\tchip\n881nl--\tcontactloos\n";
    }
    pub mod statement {
        pub const SHARD: &str = "122nl--\tsaldo\n132nl--\tcredit\n142nl--\tdebet\n862nl--\tmislukt\n";
    }
    pub mod identity {
        pub const SHARD: &str = "163nl--\tnaam\n173nl--\tadres\n183nl--\te-mail\n193nl--\ttelefoon\n203nl--\tburgerservicenummer\n213nl--\tgeboortedatum\n";
    }
    pub mod document {
        pub const SHARD: &str = "094nl--\tdatum\n104nl--\ttijd\n";
    }
    pub const RECEIPTS: &[&str] = &[super::nl::generic::SHARD, super::nl::receipt::SHARD, super::nl::document::SHARD];
    pub const STATEMENTS: &[&str] = &[super::nl::generic::SHARD, super::nl::statement::SHARD, super::nl::document::SHARD];
    pub const INVOICES: &[&str] = &[super::nl::generic::SHARD, super::nl::document::SHARD];
    pub const FINANCE: &[&str] = &[super::nl::generic::SHARD, super::nl::receipt::SHARD, super::nl::statement::SHARD, super::nl::document::SHARD];
    pub const IDENTITY: &[&str] = &[super::nl::identity::SHARD];
    pub const DOCUMENT: &[&str] = &[super::nl::document::SHARD];
}
pub mod nn {
    pub mod generic {
        pub const SHARD: &str = "010nn--\tsum\n010nn--\ttotalt\n020nn--\tdelsum\n030nn--\tmeirverdiavgift\n030nn--\tmva\n070nn--\trabatt\n110nn--\tå betale\n150nn--\tIBAN\n150nn--\tkontonummer\n220nn--\tkortnummer\n490nn--\tbestillingsnummer\n490nn--\tordrenummer\n";
    }
    pub mod receipt {
        pub const SHARD: &str = "041nn--\tkontant\n051nn--\ttilbake\n061nn--\ttips\n081nn--\ttal på varer\n551nn--\tavrunding\n571nn--\tinkl\n601nn--\tbankkort\n601nn--\tbetalt med kort\n601nn--\tmastercard\n601nn--\tvisa\n621nn--\tkvittering\n871nn--\tautorisasjon\n871nn--\tautorisasjonskode\n881nn--\tchip\n881nn--\tkontaktlaus\n881nn--\tkontaktlaust\n";
    }
    pub mod statement {
        pub const SHARD: &str = "122nn--\tsaldo\n132nn--\tkredit\n142nn--\tdebet\n";
    }
    pub mod identity {
        pub const SHARD: &str = "163nn--\tnamn\n173nn--\tadresse\n183nn--\te-post\n193nn--\ttelefon\n203nn--\tfødselsnummer\n213nn--\tfødselsdato\n";
    }
    pub mod document {
        pub const SHARD: &str = "094nn--\tdato\n104nn--\ttid\n";
    }
    pub const RECEIPTS: &[&str] = &[super::nn::generic::SHARD, super::nn::receipt::SHARD, super::nn::document::SHARD];
    pub const STATEMENTS: &[&str] = &[super::nn::generic::SHARD, super::nn::statement::SHARD, super::nn::document::SHARD];
    pub const INVOICES: &[&str] = &[super::nn::generic::SHARD, super::nn::document::SHARD];
    pub const FINANCE: &[&str] = &[super::nn::generic::SHARD, super::nn::receipt::SHARD, super::nn::statement::SHARD, super::nn::document::SHARD];
    pub const IDENTITY: &[&str] = &[super::nn::identity::SHARD];
    pub const DOCUMENT: &[&str] = &[super::nn::document::SHARD];
}
pub mod pt {
    pub mod generic {
        pub const SHARD: &str = "010pt--\ttotal\n010pt--\tvalor total\n020pt--\tsubtotal\n020pt--\ttotal parcial\n030pt--\timposto\n030pt--\tiva\n030pt--\ttotal iva\n070pt--\tdesconto\n110pt--\ttotal a pagar\n150pt--\tIBAN\n150pt--\tnúmero da conta\n220pt--\tnúmero do cartão\n490pt--\tnúmero da ordem de compra\n490pt--\tnúmero do pedido\n";
    }
    pub mod receipt {
        pub const SHARD: &str = "041pt--\tdinheiro\n051pt--\ttroco\n061pt--\tgorjeta\n081pt--\ttotal itens\n601pt--\tmastercard\n601pt--\tvisa\n621pt--\trecibo\n871pt--\tautorizacao\n871pt--\tautorização\n881pt--\taproximação\n881pt--\tchip\n";
    }
    pub mod statement {
        pub const SHARD: &str = "122pt--\tsaldo\n132pt--\tcrédito\n142pt--\tdébito\n862pt--\tfalhou\n";
    }
    pub mod identity {
        pub const SHARD: &str = "163pt--\tnome\n173pt--\tendereço\n183pt--\temail\n193pt--\tcel\n193pt--\tcelular\n193pt--\ttel\n193pt--\ttelefone\n203pt--\tCPF\n213pt--\tdata de nascimento\n";
    }
    pub mod document {
        pub const SHARD: &str = "094pt--\tdata\n104pt--\thora\n";
    }
    pub const RECEIPTS: &[&str] = &[super::pt::generic::SHARD, super::pt::receipt::SHARD, super::pt::document::SHARD];
    pub const STATEMENTS: &[&str] = &[super::pt::generic::SHARD, super::pt::statement::SHARD, super::pt::document::SHARD];
    pub const INVOICES: &[&str] = &[super::pt::generic::SHARD, super::pt::document::SHARD];
    pub const FINANCE: &[&str] = &[super::pt::generic::SHARD, super::pt::receipt::SHARD, super::pt::statement::SHARD, super::pt::document::SHARD];
    pub const IDENTITY: &[&str] = &[super::pt::identity::SHARD];
    pub const DOCUMENT: &[&str] = &[super::pt::document::SHARD];
}
pub mod ru {
    pub mod generic {
        pub const SHARD: &str = "010ru--\tвсего\n010ru--\tитого\n020ru--\tподытог\n030ru--\tналог\n030ru--\tндс\n070ru--\tскидка\n110ru--\tк оплате\n150ru--\tномер счета\n220ru--\tномер карты\n";
    }
    pub mod receipt {
        pub const SHARD: &str = "041ru--\tналичные\n051ru--\tсдача\n061ru--\tчаевые\n081ru--\tколичество\n621ru--\tчек\n";
    }
    pub mod statement {
        pub const SHARD: &str = "122ru--\tостаток\n132ru--\tкредит\n142ru--\tдебет\n";
    }
    pub mod identity {
        pub const SHARD: &str = "163ru--\tФИО\n163ru--\tимя\n173ru--\tадрес\n183ru--\tэлектронная почта\n193ru--\tтелефон\n213ru--\tдата рождения\n263ru--\tномер паспорта\n";
    }
    pub mod document {
        pub const SHARD: &str = "094ru--\tдата\n104ru--\tвремя\n";
    }
    pub const RECEIPTS: &[&str] = &[super::ru::generic::SHARD, super::ru::receipt::SHARD, super::ru::document::SHARD];
    pub const STATEMENTS: &[&str] = &[super::ru::generic::SHARD, super::ru::statement::SHARD, super::ru::document::SHARD];
    pub const INVOICES: &[&str] = &[super::ru::generic::SHARD, super::ru::document::SHARD];
    pub const FINANCE: &[&str] = &[super::ru::generic::SHARD, super::ru::receipt::SHARD, super::ru::statement::SHARD, super::ru::document::SHARD];
    pub const IDENTITY: &[&str] = &[super::ru::identity::SHARD];
    pub const DOCUMENT: &[&str] = &[super::ru::document::SHARD];
}
pub mod sv {
    pub mod generic {
        pub const SHARD: &str = "010sv--\tsumma\n010sv--\tsumma inkl moms\n010sv--\tsumma totalt\n010sv--\ttotalsumma\n010sv--\ttotalt\n010sv--\ttotalt inkl moms\n020sv--\tdelsumma\n020sv--\tsumma exkl moms\n030sv--\tmoms\n030sv--\tsumma moms\n030sv--\ttotal moms\n030sv--\tvarav moms\n070sv--\trabatt\n110sv--\tatt betala\n110sv--\tatt betala sek\n110sv--\tbelopp att betala\n110sv--\ttotalt att betala\n150sv--\tIBAN\n150sv--\tkontonummer\n220sv--\tkortnummer\n480sv--\tfakturanummer\n490sv--\tbeställningsnummer\n490sv--\tinköpsordernummer\n490sv--\tordernummer\n690sv--\tinbetalning\n710sv--\tnettolön\n720sv--\tbruttolön\n730sv--\tsumma avdrag\n";
    }
    pub mod receipt {
        pub const SHARD: &str = "041sv--\tkontant\n041sv--\tkontanter\n051sv--\ttillbaka\n051sv--\tväxel\n061sv--\tdricks\n081sv--\tantal varor\n551sv--\tavrundning\n551sv--\töresavrundning\n561sv--\tserviceavgift\n571sv--\tinkl\n571sv--\tinklusive\n581sv--\tefter avrundning\n601sv--\tbankkort\n601sv--\tbetalt med kort\n601sv--\tkortbetalning\n601sv--\tkortköp\n601sv--\tmastercard\n601sv--\tvisa\n621sv--\tkassakvitto\n621sv--\tkvitto\n651sv--\tAB\n871sv--\tauktorisation\n871sv--\tauktorisationskod\n871sv--\tauktorisering\n881sv--\tchip\n881sv--\tkontaktlös\n881sv--\tkontaktlöst\n";
    }
    pub mod statement {
        pub const SHARD: &str = "122sv--\tsaldo\n132sv--\tkredit\n142sv--\tdebet\n592sv--\tbank\n672sv--\tingående saldo\n682sv--\tutgående saldo\n702sv--\tlägsta belopp\n862sv--\tmisslyckades\n";
    }
    pub mod identity {
        pub const SHARD: &str = "163sv--\tkontohavare\n163sv--\tkundnamn\n163sv--\tnamn\n173sv--\tadress\n173sv--\tfakturaadress\n173sv--\tpostadress\n183sv--\te-post\n193sv--\tmob\n193sv--\ttel\n193sv--\ttelefon\n193sv--\ttelefonnummer\n203sv--\tpersonnummer\n203sv--\tsamordningsnummer\n213sv--\tfödelsedatum\n273sv--\tförnamn\n283sv--\tefternamn\n293sv--\tpostnummer\n";
    }
    pub mod document {
        pub const SHARD: &str = "094sv--\tdatum\n094sv--\tfakturadatum\n094sv--\tköpdatum\n104sv--\tklockslag\n104sv--\ttid\n394sv--\tförfallodatum\n664sv--\tapr\n664sv--\taug\n664sv--\tdec\n664sv--\tfeb\n664sv--\tjan\n664sv--\tjul\n664sv--\tjun\n664sv--\tmaj\n664sv--\tmar\n664sv--\tnov\n664sv--\tokt\n664sv--\tsep\n";
    }
    pub const RECEIPTS: &[&str] = &[super::sv::generic::SHARD, super::sv::receipt::SHARD, super::sv::document::SHARD];
    pub const STATEMENTS: &[&str] = &[super::sv::generic::SHARD, super::sv::statement::SHARD, super::sv::document::SHARD];
    pub const INVOICES: &[&str] = &[super::sv::generic::SHARD, super::sv::document::SHARD];
    pub const FINANCE: &[&str] = &[super::sv::generic::SHARD, super::sv::receipt::SHARD, super::sv::statement::SHARD, super::sv::document::SHARD];
    pub const IDENTITY: &[&str] = &[super::sv::identity::SHARD];
    pub const DOCUMENT: &[&str] = &[super::sv::document::SHARD];
}
pub mod zh {
    pub mod generic {
        pub const SHARD: &str = "010zh--\t合計\n010zh--\t合计\n010zh--\t总计\n010zh--\t总金额\n010zh--\t總計\n020zh--\t小計\n020zh--\t小计\n030zh--\t稅額\n030zh--\t税金\n030zh--\t税额\n070zh--\t折扣\n110zh--\t应付\n110zh--\t應付\n150zh--\t戶口號碼\n150zh--\t账号\n150zh--\t银行账号\n220zh--\t卡号\n490zh--\t採購單號\n490zh--\t採購訂單編號\n490zh--\t訂單編號\n490zh--\t订单编号\n490zh--\t采购单号\n490zh--\t采购订单号\n";
    }
    pub mod receipt {
        pub const SHARD: &str = "041zh--\t现金\n041zh--\t現金\n051zh--\t找零\n061zh--\t小費\n061zh--\t小费\n081zh--\t数量\n601zh--\tmastercard\n601zh--\tvisa\n621zh--\t收据\n871zh--\t授权号\n871zh--\t授权码\n871zh--\t授權碼\n871zh--\t授權號\n881zh--\t晶片\n881zh--\t芯片\n881zh--\t非接触\n881zh--\t非接觸\n";
    }
    pub mod statement {
        pub const SHARD: &str = "122zh--\t余额\n122zh--\t結餘\n122zh--\t餘額\n132zh--\t贷方\n142zh--\t借方\n672zh--\t期初余额\n682zh--\t期末余额\n742zh--\t存入總額\n752zh--\t提取總額\n";
    }
    pub mod identity {
        pub const SHARD: &str = "163zh--\t姓名\n173zh--\t地址\n183zh--\t电子邮件\n193zh--\t电话\n203zh--\t身份证号\n213zh--\t出生日期\n";
    }
    pub mod document {
        pub const SHARD: &str = "094zh--\t日期\n104zh--\t时间\n104zh--\t時間\n404zh--\t账单日期\n";
    }
    pub const RECEIPTS: &[&str] = &[super::zh::generic::SHARD, super::zh::receipt::SHARD, super::zh::document::SHARD];
    pub const STATEMENTS: &[&str] = &[super::zh::generic::SHARD, super::zh::statement::SHARD, super::zh::document::SHARD];
    pub const INVOICES: &[&str] = &[super::zh::generic::SHARD, super::zh::document::SHARD];
    pub const FINANCE: &[&str] = &[super::zh::generic::SHARD, super::zh::receipt::SHARD, super::zh::statement::SHARD, super::zh::document::SHARD];
    pub const IDENTITY: &[&str] = &[super::zh::identity::SHARD];
    pub const DOCUMENT: &[&str] = &[super::zh::document::SHARD];
}
pub const RECEIPTS: &[&str] = &[
    ar::generic::SHARD,
    ar::receipt::SHARD,
    ar::document::SHARD,
    da::generic::SHARD,
    da::receipt::SHARD,
    da::document::SHARD,
    de::generic::SHARD,
    de::receipt::SHARD,
    de::document::SHARD,
    en::generic::SHARD,
    en::receipt::SHARD,
    en::document::SHARD,
    en_gb::generic::SHARD,
    en_my::receipt::SHARD,
    en_us::generic::SHARD,
    es::generic::SHARD,
    es::receipt::SHARD,
    es::document::SHARD,
    es_mx::generic::SHARD,
    fi::generic::SHARD,
    fi::receipt::SHARD,
    fi::document::SHARD,
    fr::generic::SHARD,
    fr::receipt::SHARD,
    fr::document::SHARD,
    hi::generic::SHARD,
    hi::receipt::SHARD,
    hi::document::SHARD,
    id::generic::SHARD,
    id::receipt::SHARD,
    id::document::SHARD,
    is::generic::SHARD,
    is::receipt::SHARD,
    is::document::SHARD,
    it::generic::SHARD,
    it::receipt::SHARD,
    it::document::SHARD,
    ja::generic::SHARD,
    ja::receipt::SHARD,
    ja::document::SHARD,
    ko::generic::SHARD,
    ko::receipt::SHARD,
    ko::document::SHARD,
    ms::generic::SHARD,
    ms::receipt::SHARD,
    ms::document::SHARD,
    nb::generic::SHARD,
    nb::receipt::SHARD,
    nb::document::SHARD,
    nl::generic::SHARD,
    nl::receipt::SHARD,
    nl::document::SHARD,
    nn::generic::SHARD,
    nn::receipt::SHARD,
    nn::document::SHARD,
    pt::generic::SHARD,
    pt::receipt::SHARD,
    pt::document::SHARD,
    ru::generic::SHARD,
    ru::receipt::SHARD,
    ru::document::SHARD,
    sv::generic::SHARD,
    sv::receipt::SHARD,
    sv::document::SHARD,
    zh::generic::SHARD,
    zh::receipt::SHARD,
    zh::document::SHARD,
];
pub const STATEMENTS: &[&str] = &[
    ar::generic::SHARD,
    ar::statement::SHARD,
    ar::document::SHARD,
    da::generic::SHARD,
    da::statement::SHARD,
    da::document::SHARD,
    de::generic::SHARD,
    de::statement::SHARD,
    de::document::SHARD,
    en::generic::SHARD,
    en::statement::SHARD,
    en::document::SHARD,
    en_gb::generic::SHARD,
    en_us::generic::SHARD,
    es::generic::SHARD,
    es::statement::SHARD,
    es::document::SHARD,
    es_mx::generic::SHARD,
    fi::generic::SHARD,
    fi::statement::SHARD,
    fi::document::SHARD,
    fr::generic::SHARD,
    fr::statement::SHARD,
    fr::document::SHARD,
    hi::generic::SHARD,
    hi::statement::SHARD,
    hi::document::SHARD,
    id::generic::SHARD,
    id::statement::SHARD,
    id::document::SHARD,
    is::generic::SHARD,
    is::statement::SHARD,
    is::document::SHARD,
    it::generic::SHARD,
    it::statement::SHARD,
    it::document::SHARD,
    ja::generic::SHARD,
    ja::statement::SHARD,
    ja::document::SHARD,
    ko::generic::SHARD,
    ko::statement::SHARD,
    ko::document::SHARD,
    ms::generic::SHARD,
    ms::statement::SHARD,
    ms::document::SHARD,
    nb::generic::SHARD,
    nb::statement::SHARD,
    nb::document::SHARD,
    nl::generic::SHARD,
    nl::statement::SHARD,
    nl::document::SHARD,
    nn::generic::SHARD,
    nn::statement::SHARD,
    nn::document::SHARD,
    pt::generic::SHARD,
    pt::statement::SHARD,
    pt::document::SHARD,
    ru::generic::SHARD,
    ru::statement::SHARD,
    ru::document::SHARD,
    sv::generic::SHARD,
    sv::statement::SHARD,
    sv::document::SHARD,
    zh::generic::SHARD,
    zh::statement::SHARD,
    zh::document::SHARD,
];
pub const INVOICES: &[&str] = &[
    ar::generic::SHARD,
    ar::document::SHARD,
    da::generic::SHARD,
    da::document::SHARD,
    de::generic::SHARD,
    de::document::SHARD,
    en::generic::SHARD,
    en::document::SHARD,
    en_gb::generic::SHARD,
    en_us::generic::SHARD,
    es::generic::SHARD,
    es::document::SHARD,
    es_mx::generic::SHARD,
    fi::generic::SHARD,
    fi::document::SHARD,
    fr::generic::SHARD,
    fr::document::SHARD,
    hi::generic::SHARD,
    hi::document::SHARD,
    id::generic::SHARD,
    id::document::SHARD,
    is::generic::SHARD,
    is::document::SHARD,
    it::generic::SHARD,
    it::document::SHARD,
    ja::generic::SHARD,
    ja::document::SHARD,
    ko::generic::SHARD,
    ko::document::SHARD,
    ms::generic::SHARD,
    ms::document::SHARD,
    nb::generic::SHARD,
    nb::document::SHARD,
    nl::generic::SHARD,
    nl::document::SHARD,
    nn::generic::SHARD,
    nn::document::SHARD,
    pt::generic::SHARD,
    pt::document::SHARD,
    ru::generic::SHARD,
    ru::document::SHARD,
    sv::generic::SHARD,
    sv::document::SHARD,
    zh::generic::SHARD,
    zh::document::SHARD,
];
pub const FINANCE: &[&str] = &[
    ar::generic::SHARD,
    ar::receipt::SHARD,
    ar::statement::SHARD,
    ar::document::SHARD,
    da::generic::SHARD,
    da::receipt::SHARD,
    da::statement::SHARD,
    da::document::SHARD,
    de::generic::SHARD,
    de::receipt::SHARD,
    de::statement::SHARD,
    de::document::SHARD,
    en::generic::SHARD,
    en::receipt::SHARD,
    en::statement::SHARD,
    en::document::SHARD,
    en_gb::generic::SHARD,
    en_my::receipt::SHARD,
    en_us::generic::SHARD,
    es::generic::SHARD,
    es::receipt::SHARD,
    es::statement::SHARD,
    es::document::SHARD,
    es_mx::generic::SHARD,
    fi::generic::SHARD,
    fi::receipt::SHARD,
    fi::statement::SHARD,
    fi::document::SHARD,
    fr::generic::SHARD,
    fr::receipt::SHARD,
    fr::statement::SHARD,
    fr::document::SHARD,
    hi::generic::SHARD,
    hi::receipt::SHARD,
    hi::statement::SHARD,
    hi::document::SHARD,
    id::generic::SHARD,
    id::receipt::SHARD,
    id::statement::SHARD,
    id::document::SHARD,
    is::generic::SHARD,
    is::receipt::SHARD,
    is::statement::SHARD,
    is::document::SHARD,
    it::generic::SHARD,
    it::receipt::SHARD,
    it::statement::SHARD,
    it::document::SHARD,
    ja::generic::SHARD,
    ja::receipt::SHARD,
    ja::statement::SHARD,
    ja::document::SHARD,
    ko::generic::SHARD,
    ko::receipt::SHARD,
    ko::statement::SHARD,
    ko::document::SHARD,
    ms::generic::SHARD,
    ms::receipt::SHARD,
    ms::statement::SHARD,
    ms::document::SHARD,
    nb::generic::SHARD,
    nb::receipt::SHARD,
    nb::statement::SHARD,
    nb::document::SHARD,
    nl::generic::SHARD,
    nl::receipt::SHARD,
    nl::statement::SHARD,
    nl::document::SHARD,
    nn::generic::SHARD,
    nn::receipt::SHARD,
    nn::statement::SHARD,
    nn::document::SHARD,
    pt::generic::SHARD,
    pt::receipt::SHARD,
    pt::statement::SHARD,
    pt::document::SHARD,
    ru::generic::SHARD,
    ru::receipt::SHARD,
    ru::statement::SHARD,
    ru::document::SHARD,
    sv::generic::SHARD,
    sv::receipt::SHARD,
    sv::statement::SHARD,
    sv::document::SHARD,
    zh::generic::SHARD,
    zh::receipt::SHARD,
    zh::statement::SHARD,
    zh::document::SHARD,
];
pub const IDENTITY: &[&str] = &[
    ar::identity::SHARD,
    da::identity::SHARD,
    de::identity::SHARD,
    en::identity::SHARD,
    en_my::identity::SHARD,
    es::identity::SHARD,
    fi::identity::SHARD,
    fr::identity::SHARD,
    hi::identity::SHARD,
    id::identity::SHARD,
    is::identity::SHARD,
    it::identity::SHARD,
    ja::identity::SHARD,
    ko::identity::SHARD,
    ms::identity::SHARD,
    nb::identity::SHARD,
    nl::identity::SHARD,
    nn::identity::SHARD,
    pt::identity::SHARD,
    ru::identity::SHARD,
    sv::identity::SHARD,
    zh::identity::SHARD,
];
pub const DOCUMENT: &[&str] = &[
    ar::document::SHARD,
    da::document::SHARD,
    de::document::SHARD,
    en::document::SHARD,
    es::document::SHARD,
    fi::document::SHARD,
    fr::document::SHARD,
    hi::document::SHARD,
    id::document::SHARD,
    is::document::SHARD,
    it::document::SHARD,
    ja::document::SHARD,
    ko::document::SHARD,
    ms::document::SHARD,
    nb::document::SHARD,
    nl::document::SHARD,
    nn::document::SHARD,
    pt::document::SHARD,
    ru::document::SHARD,
    sv::document::SHARD,
    zh::document::SHARD,
];
pub const EVERYTHING: &[&str] = &[
    ar::generic::SHARD,
    ar::receipt::SHARD,
    ar::statement::SHARD,
    ar::identity::SHARD,
    ar::document::SHARD,
    da::generic::SHARD,
    da::receipt::SHARD,
    da::statement::SHARD,
    da::identity::SHARD,
    da::document::SHARD,
    de::generic::SHARD,
    de::receipt::SHARD,
    de::statement::SHARD,
    de::identity::SHARD,
    de::document::SHARD,
    en::generic::SHARD,
    en::receipt::SHARD,
    en::statement::SHARD,
    en::identity::SHARD,
    en::document::SHARD,
    en_gb::generic::SHARD,
    en_my::receipt::SHARD,
    en_my::identity::SHARD,
    en_us::generic::SHARD,
    es::generic::SHARD,
    es::receipt::SHARD,
    es::statement::SHARD,
    es::identity::SHARD,
    es::document::SHARD,
    es_mx::generic::SHARD,
    fi::generic::SHARD,
    fi::receipt::SHARD,
    fi::statement::SHARD,
    fi::identity::SHARD,
    fi::document::SHARD,
    fr::generic::SHARD,
    fr::receipt::SHARD,
    fr::statement::SHARD,
    fr::identity::SHARD,
    fr::document::SHARD,
    hi::generic::SHARD,
    hi::receipt::SHARD,
    hi::statement::SHARD,
    hi::identity::SHARD,
    hi::document::SHARD,
    id::generic::SHARD,
    id::receipt::SHARD,
    id::statement::SHARD,
    id::identity::SHARD,
    id::document::SHARD,
    is::generic::SHARD,
    is::receipt::SHARD,
    is::statement::SHARD,
    is::identity::SHARD,
    is::document::SHARD,
    it::generic::SHARD,
    it::receipt::SHARD,
    it::statement::SHARD,
    it::identity::SHARD,
    it::document::SHARD,
    ja::generic::SHARD,
    ja::receipt::SHARD,
    ja::statement::SHARD,
    ja::identity::SHARD,
    ja::document::SHARD,
    ko::generic::SHARD,
    ko::receipt::SHARD,
    ko::statement::SHARD,
    ko::identity::SHARD,
    ko::document::SHARD,
    ms::generic::SHARD,
    ms::receipt::SHARD,
    ms::statement::SHARD,
    ms::identity::SHARD,
    ms::document::SHARD,
    nb::generic::SHARD,
    nb::receipt::SHARD,
    nb::statement::SHARD,
    nb::identity::SHARD,
    nb::document::SHARD,
    nl::generic::SHARD,
    nl::receipt::SHARD,
    nl::statement::SHARD,
    nl::identity::SHARD,
    nl::document::SHARD,
    nn::generic::SHARD,
    nn::receipt::SHARD,
    nn::statement::SHARD,
    nn::identity::SHARD,
    nn::document::SHARD,
    pt::generic::SHARD,
    pt::receipt::SHARD,
    pt::statement::SHARD,
    pt::identity::SHARD,
    pt::document::SHARD,
    ru::generic::SHARD,
    ru::receipt::SHARD,
    ru::statement::SHARD,
    ru::identity::SHARD,
    ru::document::SHARD,
    sv::generic::SHARD,
    sv::receipt::SHARD,
    sv::statement::SHARD,
    sv::identity::SHARD,
    sv::document::SHARD,
    zh::generic::SHARD,
    zh::receipt::SHARD,
    zh::statement::SHARD,
    zh::identity::SHARD,
    zh::document::SHARD,
];
