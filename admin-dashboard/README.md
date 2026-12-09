# MuleNet local admin console

Run from the repository root with Python 3.10 or newer.

```sh
python3 admin-dashboard/server.py
```

Open [http://127.0.0.1:17070/login](http://127.0.0.1:17070/login). Sign in as `admin` with the password you set at startup. For repeated local runs, `--password-file` can read an existing owner-only file instead of prompting. Sessions expire after 30 minutes and are cleared when the process exits.

If the relay is already running locally on port 3000, launch the console with `--relay-port 3000`. Refresh health to request the relay's `/healthz` endpoint. The dashboard's performance data comes from the [recorded delivery audit](../docs/delivery-audit.md); exporting the benchmark downloads those aggregate measurements. The console reads no messages, packet buffers, account IDs, or cryptographic keys. Device and radio measurements remain pending.

The server binds to `127.0.0.1`, checks the Host and Origin headers, and keeps session state in memory. It is designed for read-only local administration over loopback HTTP.
