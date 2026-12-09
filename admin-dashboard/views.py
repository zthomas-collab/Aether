"""Server-rendered pages for the local operations console."""

from html import escape


ICONS = {
    "mark": '<path d="M4 17V8l4-3 4 6 4-6 4 3v9l-8 4-8-4m8-6v10"/><circle cx="4" cy="17" r="1.3"/><circle cx="20" cy="17" r="1.3"/><circle cx="12" cy="11" r="1.3"/>',
    "grid": '<rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/><rect x="14" y="14" width="7" height="7" rx="1"/>',
    "signal": '<path d="M3 12h4l3-7 4 14 3-7h4"/>',
    "layers": '<path d="m12 3 9 5-9 5-9-5 9-5Zm-9 9 9 5 9-5M3 16l9 5 9-5"/>',
    "mesh": '<circle cx="12" cy="5" r="2"/><circle cx="5" cy="18" r="2"/><circle cx="19" cy="18" r="2"/><path d="M11 7 6 16m7-9 5 9m-11 2h10"/>',
    "arrow": '<path d="M4 12h15m-6-6 6 6-6 6"/>',
    "out": '<path d="M10 17l5-5-5-5m5 5H3m9-8h7v16h-7"/>',
    "download": '<path d="M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4"/>',
    "refresh": '<path d="M20 11a8 8 0 1 0-2 6m2-12v6h-6"/>',
    "lock": '<rect x="5" y="10" width="14" height="11" rx="2"/><path d="M8 10V7a4 4 0 0 1 8 0v3m-4 5v2"/>',
    "check": '<path d="m5 12 4 4L19 6"/>',
    "clock": '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>',
}


def icon(name):
    return (
        '<svg aria-hidden="true" viewBox="0 0 24 24" fill="none" '
        'stroke="currentColor" stroke-width="1.65" stroke-linecap="round" '
        f'stroke-linejoin="round">{ICONS[name]}</svg>'
    )


def page(title, body, body_class="", script=False):
    javascript = '<script src="/dashboard.js" defer></script>' if script else ""
    return f"""<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>{escape(title)} | MuleNet</title><link rel="stylesheet" href="/style.css">{javascript}</head>
<body class="{body_class}">{body}</body></html>"""


def brand(label="ADMIN CONSOLE"):
    return f'<div class="brand"><span class="brand-mark">{icon("mark")}</span><span>MuleNet<small>{escape(label)}</small></span></div>'


def pill(label, tone):
    return f'<span class="pill {tone}"><span class="dot"></span>{escape(label)}</span>'


def radar():
    return """<div class="radar" aria-hidden="true">
      <span class="radar-sweep"></span><span class="radar-ring ring-1"></span>
      <span class="radar-ring ring-2"></span><span class="radar-ring ring-3"></span>
      <span class="radar-axis x"></span><span class="radar-axis y"></span>
      <span class="radar-node n1"></span><span class="radar-node n2"></span>
      <span class="radar-node n3"></span><span class="radar-node n4"></span>
      <span class="radar-center"></span></div>"""


def login(csrf, error=""):
    notice = f'<p class="form-error" role="alert">{escape(error)}</p>' if error else ""
    return page("Admin sign-in", f"""
<main class="login-shell">
  <section class="login-brand" aria-label="MuleNet Admin Console">
    {brand()}
    <div class="login-art">{radar()}<span class="art-lock">{icon("lock")}</span></div>
    <div class="login-intro">
      <p class="eyebrow">LOCAL OPERATIONS</p>
      <h1>MuleNet diagnostics</h1>
      <p>View relay health, benchmark results, and device test coverage from this machine.</p>
    </div>
  </section>
  <section class="login-form" aria-labelledby="sign-title">
    <div class="form-inner">
      <div class="form-lock">{icon("lock")}</div>
      <h2 id="sign-title">Admin sign-in</h2>
      <p>Use the password set when you started the console.</p>
      {notice}
      <form action="/login" method="post">
        <input type="hidden" name="csrf" value="{escape(csrf, quote=True)}">
        <label for="username">Username</label>
        <input autocomplete="username" id="username" name="username" value="admin" maxlength="32" required>
        <label for="password">Password</label>
        <input autocomplete="current-password" type="password" id="password" name="password" maxlength="256" required>
        <button class="button primary login-button">Sign in {icon("arrow")}</button>
      </form>
      <div class="login-foot"><span class="dot"></span> This console is only available on the local machine.</div>
    </div>
  </section>
</main>""", "login-page")


def metric(name, value, unit, description, glyph, tone=""):
    return f"""<article class="metric">
      <div class="metric-heading"><span class="metric-icon {tone}">{icon(glyph)}</span><h2>{name}</h2></div>
      <p class="metric-value">{value}<span>{unit}</span></p>
      <p class="metric-note">{description}</p>
    </article>"""


def dashboard(data, health=None, csrf=None):
    if health is None:
        console_label = "AUDIT REPORT"
        health_label = pill("Recorded results", "neutral")
        detail = "Live relay health is available from the local admin console."
        toolbar = ""
        side_bottom = ""
    else:
        relay, detail, tone = health
        console_label = "ADMIN CONSOLE"
        health_label = pill("Relay " + relay.lower(), tone)
        toolbar = f'<a class="button secondary" href="/">{icon("refresh")} Refresh health</a>'
        side_bottom = f"""
    <div class="side-bottom">
      <div class="side-context"><span>{icon("lock")}</span><div><strong>Local access</strong><small>Loopback only</small></div></div>
      <div class="side-account">
        <span class="avatar">A</span><span><strong>Admin</strong><small>Read-only access</small></span>
        <form action="/logout" method="post">
          <input type="hidden" name="csrf" value="{escape(csrf, quote=True)}">
          <button class="icon-button" title="Sign out" aria-label="Sign out">{icon("out")}</button>
        </form>
      </div>
    </div>"""
    text = data["text_sized"]
    image = data["image_sized"]
    table_rows = ""
    for label, workload in (("Text-sized batch", text), ("Image-sized batch", image)):
        upload, download = workload["upload"], workload["download"]
        table_rows += f"""<tr>
          <th scope="row">{label}<small>{workload['packets_per_batch']} frame{'s' if workload['packets_per_batch'] != 1 else ''} per request</small></th>
          <td>{upload['http_p50_ms']:.2f} ms</td><td>{upload['http_p95_ms']:.2f} ms</td>
          <td>{download['http_p50_ms']:.2f} ms</td><td>{download['http_p95_ms']:.2f} ms</td>
          <td>{upload['redis_mean_script_ms']:.3f} ms</td><td>{download['redis_mean_script_ms']:.3f} ms</td>
        </tr>"""

    checks = ""
    for glyph, label, note, state, badge in (
        ("signal", "Relay HTTP + Redis", "Upload, duplicate receipts, pagination, expiry", "Verified", "good"),
        ("layers", "Bridge queue", "Small frames first; expired and uploaded skipped", "Verified", "good"),
        ("mesh", "BLE discovery & transfer", "GATT, L2CAP, 2M PHY and disconnect recovery", "Pending", "warn"),
        ("clock", "End-to-end delivery", "Physical devices and per-hop queue timing", "Pending", "warn"),
    ):
        checks += f"""<li><span class="check-icon">{icon(glyph)}</span><div><strong>{label}</strong><small>{note}</small></div>{pill(state, badge)}</li>"""

    return page("Operations overview", f"""
<a class="skip-link" href="#main">Skip to dashboard</a>
<div class="shell" id="overview">
  <aside class="sidebar">
    {brand(console_label)}
    <div class="nav-label">OPERATIONS</div>
    <nav aria-label="Dashboard">
      <a data-nav href="#overview" aria-current="location">{icon("grid")} Overview</a>
      <a data-nav href="#relay">{icon("signal")} Relay performance</a>
      <a data-nav href="#queue">{icon("layers")} Queue performance</a>
      <a data-nav href="#devices">{icon("mesh")} Device testing</a>
    </nav>
    {side_bottom}
  </aside>

  <main id="main" class="main">
    <header class="topbar">
      <p>Operations <span>/</span> Overview</p>
      {toolbar}
    </header>
    <div class="content">
      <section class="hero" aria-labelledby="overview-title">
        {radar()}
        <div class="hero-content">
          <p class="eyebrow">MULENET OPERATIONS</p>
          <h1 id="overview-title">Network overview</h1>
          <p class="hero-description">Delivery benchmarks and device test coverage.</p>
          <div class="hero-status">{health_label}<span>{escape(detail)}</span></div>
        </div>
      </section>

      <section class="metrics" aria-label="Recorded benchmark summary">
        {metric("Text upload p95", f"{text['upload']['http_p95_ms']:.2f}", "ms", "Recorded · same-host HTTP", "signal")}
        {metric("Image download p95", f"{image['download']['http_p95_ms']:.2f}", "ms", "Recorded · 64 frames per request", "download")}
        {metric("Queue selection p50", "1.40", "ms", "Recorded · indexed SQLite", "layers")}
        {metric("Automated checks", "17", "", "Recorded · core and Redis", "check", "positive")}
      </section>

      <section class="panel relay-panel" id="relay" aria-labelledby="relay-heading">
        <div class="panel-header">
          <div><h2 id="relay-heading">Relay performance</h2><p>Recorded loopback benchmarks · {text["trials"]} requests per workload and operation</p></div>
          <a class="button secondary" href="/benchmark.json" download="mulenet-relay-benchmark.json">{icon("download")} Export benchmark</a>
        </div>
        <div class="table-wrap" tabindex="0" role="region" aria-label="Relay benchmark table">
          <table><thead><tr><th scope="col">Workload</th><th scope="col">Upload p50</th><th scope="col">Upload p95</th>
          <th scope="col">Download p50</th><th scope="col">Download p95</th><th scope="col">Redis ingest mean</th>
          <th scope="col">Redis fetch mean</th></tr></thead><tbody>{table_rows}</tbody></table>
        </div>
        <p class="panel-footnote">HTTP timings include loopback I/O. Redis timings measure script execution only.</p>
      </section>

      <div class="overview-bottom">
        <section class="panel" id="queue" aria-labelledby="queue-heading">
          <div class="panel-header"><div><h2 id="queue-heading">Queue performance</h2><p>Batch selection · 12,000 synthetic SQLite rows</p></div></div>
          <div class="queue-chart">
            <div class="chart-label"><span>Before indexing</span><strong>32.81 ms</strong></div>
            <div class="bar-track"><span class="bar baseline"></span></div>
            <div class="chart-label"><span>With index</span><strong class="mint">1.40 ms</strong></div>
            <div class="bar-track"><span class="bar current"></span></div>
            <p>Median selection time for the same upload batch.</p>
          </div>
        </section>
        <section class="panel" id="devices" aria-labelledby="devices-heading">
          <div class="panel-header"><div><h2 id="devices-heading">Test coverage</h2><p>Verified paths and remaining device checks</p></div></div>
          <ul class="checks">{checks}</ul>
        </section>
      </div>
    </div>
  </main>
</div>""", script=True)
