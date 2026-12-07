# Why SQLite

Release and quality records have to outlive the session, the workstation and often the tool that wrote them. Botty Shop keeps them in one SQLite file per project, `.botty-shop/ledger.sqlite`, and builds an immutable, signed log on top of it. The file needs no server and no network, and it moves with the project, so a copy of the directory is a complete record anyone can check.

## Where SQLite came from

D. Richard Hipp wrote SQLite in 2000 while working on damage-control software for a US Navy destroyer, the DDG-79 *Oscar Austin*, built at Bath Iron Works. The application read its data from an Informix database server, and when that server did not come up the application could not run either. Hipp's fix was to drop the server: "Why can't I pull this directly off the disk drive?" Software meant to keep working after the ship took damage could not depend on a separate process it did not control ([CoRecursive](https://corecursive.com/066-sqlite-with-richard-hipp/), [Stack Overflow](https://stackoverflow.blog/2024/04/26/supporting-the-world-s-most-used-database-engine-through-2050/), [HackerNoon](https://hackernoon.com/the-last-human-release-of-sqlite)).

That decision defines SQLite today. It is "an in-process library" with no server process, and "a complete SQL database ... is contained in a single disk file" ([About SQLite](https://www.sqlite.org/about.html)). Its authors put it plainly: "SQLite does not compete with client/server databases. SQLite competes with fopen()." Because it needs no administrator, it runs in devices "that must operate without expert human support," including automobiles, machine tools, airplanes and robots, and at "the edge of the network" for applications "that would otherwise have dodgy connectivity" ([Appropriate Uses](https://www.sqlite.org/whentouse.html)).

Manufacturers and engineering software rely on it the same way. Airbus uses it in the flight software of the A350 XWB family, Bentley Systems uses it as the file format of its MicroStation CAD/CAM product, and Bosch ships it in automotive multimedia systems ([Well-Known Users](https://www.sqlite.org/famous.html)). On the factory floor, Beckhoff integrates SQLite into its TwinCAT 3 Database Server as a file-based database that "requires no installation" ([Beckhoff](https://infosys.beckhoff.com/content/1033/tf6420_tc3_database_server/1443762187.html)), and Weidmüller's PROCON data logger writes its time series to a single SQLite file ([Weidmüller](https://support.weidmueller.com/online-documentation/latest/322745/files/Handbuch/LoggerConfiguration/LoggerConfiguration.html)).

Hipp recalls Airbus asking whether SQLite could be supported for the life of the airframe ([HackerNoon](https://hackernoon.com/the-last-human-release-of-sqlite)). The project now plans to support SQLite through 2050 and promises that database files created today stay readable and writable by future versions ([Long Term Support](https://www.sqlite.org/lts.html)). The US Library of Congress lists SQLite as a recommended storage format for datasets, alongside XML, JSON and CSV ([sqlite.org](https://www.sqlite.org/locrsf.html), [Library of Congress](https://www.loc.gov/preservation/digital/formats/fdd/fdd000461.shtml)).

The testing behind it matches that pledge. SQLite reaches 100% branch coverage and 100% MC/DC coverage, carries 590 times as much test code as library code, and runs crash tests that simulate power loss in the middle of an update ([How SQLite Is Tested](https://www.sqlite.org/testing.html)). It is built with a process inspired by DO-178B, the avionics software standard ([Highly Reliable](https://www.sqlite.org/hirely.html)). In December 2026 HackerNoon called SQLite 3.54.1, which Hipp says was "100% human written," [the last human release](https://hackernoon.com/the-last-human-release-of-sqlite). The code is in the public domain.

## How Botty Shop uses it

The executable links SQLite into itself (rusqlite with the `bundled` feature), so there is no database to install, start or reach over a network. After `init` and one `propose` in a project `my-cars`, the ledger is one file:

```sh
ls my-cars/.botty-shop
```

```text
ledger.sqlite
objects
```

SQLite supplies the parts of an immutable log that are hard to build on plain files:

- **Atomic writes.** Every command that writes takes one `BEGIN IMMEDIATE` transaction. Writes "either happen completely or not at all, even during system crashes or power failures" ([Application File Format](https://www.sqlite.org/appfileformat.html)), so a `publish` freezes a consistent review state and two publishers racing for one edition name cannot both win.
- **Readers beside the writer.** The ledger runs in write-ahead-log (WAL) mode with a 30-second busy timeout. Queries answer from the last committed state while a write holds the lock, and parallel agents take turns on the writer lock.
- **Append-only tables.** Triggers in the database file refuse `UPDATE`, `DELETE` and `REPLACE` on `records`, `tx` and `writes`, and let a review head move only forward. They bind every SQL client, not only Botty Shop:

```sh
python3 - <<'EOF'
import sqlite3
db = sqlite3.connect("my-cars/.botty-shop/ledger.sqlite")
print(db.execute("PRAGMA journal_mode").fetchone()[0])
for row in db.execute("SELECT seq, action, signer FROM tx"):
    print(*row)
try:
    db.execute("DELETE FROM tx WHERE seq = 1")
except sqlite3.DatabaseError as error:
    print(error)
EOF
```

```text
wal
1 init maker
2 propose maker
append-only ledger: transactions cannot be deleted
```

- **A signed chain over the rows.** Anyone holding the file can drop a trigger. Each transaction in `tx` names the hash of the one before it and carries its signer's Ed25519 signature, and every read checks a record against the digest its transaction logged, so an edit made around the triggers is caught later ([Append-only ledger](model.md#append-only-ledger)).

## Copying the ledger is the handoff

SQLite describes its file as a container "for transferring content from one system to another" ([Appropriate Uses](https://www.sqlite.org/whentouse.html)). For Botty Shop, a copy of the project directory is a backup, an archive and a handoff to a reviewer, and `verify` checks it offline with nothing but the copy and a public key:

```sh
cp -r my-cars handoff
botty-shop --project handoff verify --trust maker
```

```text
ledger    2 transactions, hash chain intact, 18 records match their logged digests
head      c08b9d5cab4fb2adffe64bd3fa3ae2c39052db7ee669333d5dd2d6d49ee97734
signed    maker 2 (key 768eb1f), each trusted when it signed
catalog   signers or policy changed at tx:1 (init)
verified  yes
```

Copy after writers finish. While a shop process is writing, recent commits can sit in `ledger.sqlite-wal`, which SQLite folds back into the main file when the last connection closes. To copy a ledger that is in use, use SQLite's online backup (`.backup` in the `sqlite3` shell, or `Connection.backup` in Python). WAL needs every process on the same host, so keep the project on a local disk, not a network share ([Write-Ahead Logging](https://www.sqlite.org/wal.html)).

## Sources

- D. Richard Hipp on CoRecursive #066, "The Untold Story of SQLite," July 2, 2021: <https://corecursive.com/066-sqlite-with-richard-hipp/>
- "Supporting the world's most used database engine through 2050," Stack Overflow podcast, April 26, 2024: <https://stackoverflow.blog/2024/04/26/supporting-the-world-s-most-used-database-engine-through-2050/>
- Bruce Li, "The Last Human Release of SQLite," HackerNoon, December 4, 2026: <https://hackernoon.com/the-last-human-release-of-sqlite>
- sqlite.org: [About](https://www.sqlite.org/about.html), [Appropriate Uses](https://www.sqlite.org/whentouse.html), [Application File Format](https://www.sqlite.org/appfileformat.html), [Write-Ahead Logging](https://www.sqlite.org/wal.html), [Long Term Support](https://www.sqlite.org/lts.html), [How SQLite Is Tested](https://www.sqlite.org/testing.html), [Highly Reliable](https://www.sqlite.org/hirely.html), [Well-Known Users](https://www.sqlite.org/famous.html), [Recommended Storage Format](https://www.sqlite.org/locrsf.html)
- Library of Congress, SQLite Version 3 format description: <https://www.loc.gov/preservation/digital/formats/fdd/fdd000461.shtml>
- Beckhoff TwinCAT 3 Database Server: <https://infosys.beckhoff.com/content/1033/tf6420_tc3_database_server/1443762187.html>
- Weidmüller PROCON logger configuration: <https://support.weidmueller.com/online-documentation/latest/322745/files/Handbuch/LoggerConfiguration/LoggerConfiguration.html>
