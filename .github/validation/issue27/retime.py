import gzip
import hashlib
import sys
import tarfile

PUBLISHED_MTIME = 0
FIXED_MTIME = 315619200  # 1980-01-02T00:00:00Z, tools/release/ops.clj
EXPECTED_ENTRIES = 343


def inventory(archive_name, mtime):
    with tarfile.open(archive_name, "r:gz") as archive:
        entries = {}
        for member in archive:
            assert member.mtime == mtime, f"{member.name} has mtime {member.mtime}"
            assert member.name not in entries, f"duplicate member: {member.name}"
            content = archive.extractfile(member) if member.isfile() else None
            digest = hashlib.sha256(content.read()).hexdigest() if content is not None else None
            entries[member.name] = (
                member.type, member.mode, member.size, member.uid, member.gid,
                member.uname, member.gname, member.linkname, digest,
            )
        return entries


published, retimed = sys.argv[1:]
before = inventory(published, PUBLISHED_MTIME)
assert len(before) == EXPECTED_ENTRIES, f"unexpected member count: {len(before)}"
with (
    tarfile.open(published, "r:gz") as original,
    gzip.GzipFile(retimed, "wb", mtime=0) as compressed,
    tarfile.open(fileobj=compressed, mode="w", format=tarfile.PAX_FORMAT) as fixed,
):
    for member in original:
        content = original.extractfile(member) if member.isfile() else None
        member.mtime = FIXED_MTIME
        member.pax_headers.pop("mtime", None)
        fixed.addfile(member, content)

assert inventory(retimed, FIXED_MTIME) == before, "retimed archive differs beyond mtime"
print(f"{len(before)} archive members match by metadata and file hash, with mtimes {PUBLISHED_MTIME} and {FIXED_MTIME}")
