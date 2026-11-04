//! LAN display server.
//!
//! Serves one small, self-contained display page plus the current state as JSON.
//! The page polls `/api/state` a few times a second, so any device on the same
//! network can open `http://<lan-ip>:<port>` and act as a display — no Tauri,
//! no token, no build step.

use std::io::Cursor;
use std::net::SocketAddr;
use std::sync::Arc;
use std::thread;

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::scripture::DisplayPayload;
use crate::settings::AppSettings;
use crate::templates::Template;
use crate::AppState;

/// Everything the web display needs, in one JSON object.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WebSnapshot {
    pub verse: Option<DisplayPayload>,
    pub template: Template,
    pub settings: AppSettings,
    pub blanked: bool,
    pub frozen: bool,
}

/// Bind a few ports starting at `preferred`; returns the port actually used.
pub(crate) fn start(app: AppHandle, preferred: u16) -> Result<u16, String> {
    let mut last = String::from("could not bind a port");
    for offset in 0..10u16 {
        let port = preferred.saturating_add(offset);
        let addr = SocketAddr::from(([0, 0, 0, 0], port));
        match tiny_http::Server::http(addr) {
            Ok(server) => {
                let server = Arc::new(server);
                // A few workers keep a slow asset read from blocking state polls.
                for _ in 0..4 {
                    let server = Arc::clone(&server);
                    let app = app.clone();
                    thread::spawn(move || loop {
                        match server.recv() {
                            Ok(request) => handle(request, &app),
                            Err(_) => break,
                        }
                    });
                }
                return Ok(port);
            }
            Err(err) => last = err.to_string(),
        }
    }
    Err(last)
}

fn handle(request: tiny_http::Request, app: &AppHandle) {
    let url = request.url().to_string();
    let path = url.split('?').next().unwrap_or("");

    let response = if path.is_empty() || path == "/" || path == "/index.html" {
        html(WEB_DISPLAY_HTML)
    } else if path == "/api/state" {
        json(&snapshot_json(app))
    } else if let Some(name) = path.strip_prefix("/assets/") {
        asset(app, name)
    } else {
        text(404, "Not found")
    };

    let _ = request.respond(response);
}

fn snapshot_json(app: &AppHandle) -> String {
    let state = app.state::<std::sync::Mutex<AppState>>();
    let json = match state.lock() {
        Ok(guard) => serde_json::to_string(&guard.web_snapshot()).unwrap_or_else(|_| "{}".into()),
        Err(_) => "{}".into(),
    };
    json
}

fn asset(app: &AppHandle, raw_name: &str) -> tiny_http::Response<Cursor<Vec<u8>>> {
    let name = percent_decode(raw_name);
    let path = {
        let state = app.state::<std::sync::Mutex<AppState>>();
        let found = match state.lock() {
            Ok(guard) => guard.asset_path(&name),
            Err(_) => None,
        };
        found
    };
    let Some(path) = path else {
        return text(400, "Bad request");
    };
    match std::fs::read(&path) {
        Ok(bytes) => {
            let mime = mime_guess::from_path(&path).first_or_octet_stream();
            let header =
                tiny_http::Header::from_bytes(&b"Content-Type"[..], mime.as_ref()).unwrap();
            let cache =
                tiny_http::Header::from_bytes(&b"Cache-Control"[..], &b"no-cache"[..]).unwrap();
            tiny_http::Response::from_data(bytes)
                .with_header(header)
                .with_header(cache)
        }
        Err(_) => text(404, "Not found"),
    }
}

fn html(body: &str) -> tiny_http::Response<Cursor<Vec<u8>>> {
    let header =
        tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"text/html; charset=utf-8"[..])
            .unwrap();
    tiny_http::Response::from_string(body).with_header(header)
}

fn json(body: &str) -> tiny_http::Response<Cursor<Vec<u8>>> {
    let header =
        tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..]).unwrap();
    tiny_http::Response::from_string(body).with_header(header)
}

fn text(status: u16, body: &str) -> tiny_http::Response<Cursor<Vec<u8>>> {
    tiny_http::Response::from_string(body).with_status_code(status)
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let (Some(high), Some(low)) = (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                out.push(high * 16 + low);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::percent_decode;

    #[test]
    fn percent_decodes_asset_names() {
        assert_eq!(percent_decode("logo.png"), "logo.png");
        assert_eq!(percent_decode("my%20file.png"), "my file.png");
        assert_eq!(percent_decode("a%2Fb"), "a/b");
        assert_eq!(percent_decode("bad%zz"), "bad%zz");
    }
}

const WEB_DISPLAY_HTML: &str = r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>BibleShow Display</title>
<style>
  html, body { margin: 0; height: 100%; background: #05070d; overflow: hidden; }
  body { font-family: Inter, system-ui, -apple-system, sans-serif; cursor: none; }
  #stage { position: fixed; inset: 0; }
  #frame { position: absolute; inset: 0; width: 100%; height: 100%; border: 0; display: none; background: transparent; }
  #simple { position: absolute; inset: 0; display: none; box-sizing: border-box; padding: 4vmin 5vmin; align-items: center; justify-content: center; }
  #idle { position: absolute; inset: 0; display: none; align-items: center; justify-content: center; flex-direction: column; text-align: center; }
  #idle h1 { font-size: 2.4vmin; font-weight: 500; letter-spacing: .3em; text-transform: uppercase; margin: 0 0 1.6vmin; opacity: .55; }
  #idle p { font-size: 1.7vmin; margin: 0; font-family: ui-monospace, monospace; opacity: .35; }
  #blank { position: fixed; inset: 0; background: #000; display: none; }
</style>
</head>
<body>
<div id="stage">
  <iframe id="frame" sandbox="allow-scripts" title="Template"></iframe>
  <div id="simple"></div>
  <div id="idle"><h1></h1><p></p></div>
</div>
<div id="blank"></div>
<script>
(function () {
  var frame = document.getElementById("frame");
  var simple = document.getElementById("simple");
  var idle = document.getElementById("idle");
  var blank = document.getElementById("blank");
  var shownVerse = null;
  var lastKey = "";

  function escapeHtml(value) {
    return String(value == null ? "" : value).replace(/[&<>"]/g, function (c) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c];
    });
  }

  function resolveAssets(code) {
    if (!code || code.indexOf("{{asset:") < 0) return code;
    return code.replace(/\{\{\s*asset:\s*([^}]+?)\s*\}\}/g, function (_, name) {
      return "/assets/" + encodeURIComponent(name);
    });
  }

  function srcdoc(template, verse) {
    var background = template.background || "#05070d";
    var data = JSON.stringify(verse == null ? null : verse).replace(/</g, "\\u003c");
    return (
      '<!doctype html><html><head><meta charset="utf-8"><style>' +
      "html,body{margin:0;padding:0;height:100%;overflow:hidden;background:" + background + ";}" +
      "</style></head><body>" +
      "<script>window.verse=" + data + ";<\/script>" +
      resolveAssets(template.code || "") +
      "<script>try{if(typeof window.render==='function')window.render(window.verse);}catch(e){" +
      "var p=document.createElement('pre');" +
      "p.style.cssText='position:fixed;left:8px;bottom:8px;margin:0;padding:6px 8px;background:rgba(0,0,0,.7);color:#ff7b72;font:12px monospace;white-space:pre-wrap';" +
      "p.textContent='Template error: '+e.message;document.body.appendChild(p);}" +
      "<\/script></body></html>"
    );
  }

  function renderSimple(template, verse) {
    var html = "";
    if (template.showReference) {
      var reference = template.uppercaseReference ? String(verse.reference).toUpperCase() : verse.reference;
      html +=
        '<div style="font-size:calc(var(--fs) * .42);font-weight:600;letter-spacing:.16em;' +
        "color:" + (template.referenceColor || "#b4befe") + ';text-align:center;margin-bottom:.6em">' +
        escapeHtml(reference) + "</div>";
    }
    html += '<div style="display:flex;flex-direction:column;gap:.5em">';
    (verse.lines || []).forEach(function (line) {
      var tag =
        template.showTag && verse.mode !== "single"
          ? '<div style="font-family:ui-monospace,monospace;font-size:calc(var(--fs) * .22);' +
            "letter-spacing:.16em;color:" + (template.tagColor || "#f5c2e7") + '">' +
            escapeHtml(line.abbreviation) + "</div>"
          : "";
      html +=
        '<div style="text-align:center">' + tag +
        '<div style="font-size:var(--fs);font-weight:500;line-height:1.3">' +
        escapeHtml(line.text) + "</div></div>";
    });
    html += "</div>";
    simple.innerHTML = html;
  }

  function apply(snapshot) {
    blank.style.display = snapshot.blanked ? "block" : "none";
    if (snapshot.blanked) return;

    var template = snapshot.template || {};
    var verse = snapshot.verse;

    // Freeze holds the verse that was already on screen; clear still clears.
    if (snapshot.frozen && verse && shownVerse) {
      verse = shownVerse;
    } else {
      shownVerse = verse;
    }

    if (!verse) {
      lastKey = "";
      frame.style.display = "none";
      simple.style.display = "none";
      idle.style.display = "flex";
      idle.style.background = template.background || "#1e1e2e";
      idle.style.color = template.foreground || "#cdd6f4";
      var heading = idle.querySelector("h1");
      var line = idle.querySelector("p");
      var settings = snapshot.settings || {};
      heading.textContent = settings.showBranding ? settings.churchName || "BibleShow" : "BibleShow";
      heading.style.color = template.referenceColor || "#b4befe";
      line.textContent = settings.idleMessage || "";
      return;
    }

    idle.style.display = "none";
    var code = (template.code || "").trim();
    var key = JSON.stringify([verse, template]);
    if (key === lastKey) return;
    lastKey = key;

    if (code) {
      frame.style.display = "block";
      simple.style.display = "none";
      frame.srcdoc = srcdoc(template, verse);
    } else {
      frame.style.display = "none";
      simple.style.display = "flex";
      simple.style.background = template.background || "#1e1e2e";
      simple.style.color = template.foreground || "#cdd6f4";
      simple.style.setProperty("--fs", (template.fontSize || 5.2) + "vmin");
      renderSimple(template, verse);
    }
  }

  function load() {
    fetch("/api/state", { cache: "no-store" })
      .then(function (response) { return response.json(); })
      .then(apply)
      .catch(function () {});
  }

  load();
  setInterval(load, 250);
})();
</script>
</body>
</html>
"##;
