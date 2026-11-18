# Read-only: copies the Windows notification database and prints toasts whose payload contains argv[1].
import os, shutil, sqlite3, sys, tempfile
sys.stdout.reconfigure(encoding="utf-8")
src = os.path.expandvars(r"%LOCALAPPDATA%\Microsoft\Windows\Notifications")
tmp = tempfile.mkdtemp()
for name in ("wpndatabase.db", "wpndatabase.db-wal", "wpndatabase.db-shm"):
    if os.path.exists(os.path.join(src, name)):
        shutil.copy2(os.path.join(src, name), os.path.join(tmp, name))
con = sqlite3.connect(os.path.join(tmp, "wpndatabase.db"))
needle = sys.argv[1]
rows = con.execute("SELECT Id, ArrivalTime, CAST(Payload AS TEXT) FROM Notification WHERE CAST(Payload AS TEXT) LIKE ?", (f"%{needle}%",)).fetchall()
con.close(); shutil.rmtree(tmp, ignore_errors=True)
print(len(rows))
for r in rows[-5:]:
    print(r[0], r[1], r[2][:300].replace("\n", " "))
