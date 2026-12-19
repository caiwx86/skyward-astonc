//! The page a browser opens on the phone: a small file manager, and the
//! form that hands a long package URL back to the recovery. Everything is
//! inlined so the page needs nothing from the internet while the phone is
//! in recovery.

/// The one page, its styles and its script. Data comes from `/browse` as
/// JSON and is put on the page as text, never as HTML.
pub const PAGE: &str = r#"<!doctype html>
<html lang=en><meta charset=utf-8>
<meta name=viewport content="width=device-width,initial-scale=1">
<title>Skyward files</title>
<style>
:root{--bg:#f6f7f9;--card:#fff;--ink:#1b1f24;--dim:#6a737d;--line:#e3e7eb;--accent:#1a73e8;--bad:#c5221f}
@media(prefers-color-scheme:dark){:root{--bg:#15181c;--card:#20252b;--ink:#e8eaed;--dim:#9aa0a6;--line:#333a42;--accent:#8ab4f8;--bad:#f28b82}}
*{box-sizing:border-box}html,body{overflow-x:hidden}
body{margin:0;background:var(--bg);color:var(--ink);font:15px/1.5 system-ui,-apple-system,Segoe UI,Roboto,sans-serif}
header{padding:18px 20px 10px;display:flex;flex-wrap:wrap;align-items:baseline;gap:12px}
h1{font-size:20px;margin:0}h1 small{font-weight:400;color:var(--dim)}
#meta{color:var(--dim);font-size:13px;margin-left:auto}
main{max-width:960px;margin:0 auto;padding:0 16px 40px}
.card{background:var(--card);border:1px solid var(--line);border-radius:12px;margin-bottom:14px;overflow:hidden}
.bar{display:flex;flex-wrap:wrap;gap:8px;align-items:center;padding:10px 12px;border-bottom:1px solid var(--line)}
#crumbs{flex:1;min-width:0;word-break:break-all}
#crumbs a{color:var(--accent);text-decoration:none}#crumbs span{color:var(--dim)}
button,.btn{font:inherit;color:var(--ink);background:var(--card);border:1px solid var(--line);border-radius:8px;padding:6px 12px;cursor:pointer}
button:hover,.btn:hover{border-color:var(--accent)}button.primary{background:var(--accent);color:#fff;border-color:var(--accent)}
input{font:inherit;color:var(--ink);background:var(--bg);border:1px solid var(--line);border-radius:8px;padding:7px 10px;min-width:0}
input[type=text],input[type=url]{flex:1}
#pin{width:120px}
.row{display:flex;align-items:center;gap:10px;padding:9px 12px;border-bottom:1px solid var(--line)}
.row:last-child{border-bottom:0}.row:hover{background:var(--bg)}
.icon{width:22px;text-align:center;color:var(--dim)}
.name{flex:1;min-width:0;word-break:break-all;color:var(--accent);text-decoration:none;cursor:pointer}
.name.dir{font-weight:600}
.size{color:var(--dim);font-size:12px;white-space:nowrap;width:82px;text-align:right}
.date{color:var(--dim);font-size:12px;white-space:nowrap;width:130px;text-align:right}
.act{border:0;background:none;color:var(--dim);padding:2px 5px}
.act:hover{color:var(--bad)}
.empty{padding:24px;color:var(--dim);text-align:center}
.sec{padding:14px 16px}.sec h2{font-size:15px;margin:0 0 8px}.sec p{color:var(--dim);font-size:13px;margin:0 0 10px}
form{display:flex;gap:8px;flex-wrap:wrap}#msg{font-size:13px;margin-top:8px;color:var(--dim);word-break:break-all}
a.log{color:var(--accent);font-size:13px}
@media(max-width:600px){
 .date{display:none}.size{width:64px;font-size:11px}
 .act{padding:2px 3px;font-size:12px}
 .bar{gap:6px;padding:8px 10px}#crumbs{min-width:100%}#pin{flex:1 1 100%}
 form input[type=url],form button{flex:1 1 100%}
 .sec{padding:12px}.row{padding:8px 10px;gap:6px}
}
</style>
<body>
<header><h1>Skyward <small>files</small></h1><div id=meta></div></header>
<main>
<div class=card>
 <div class=bar>
  <div id=crumbs></div>
  <label class=btn>Upload<input id=files type=file multiple hidden></label>
  <button id=mkdir>New folder</button>
  <input id=pin type=text inputmode=numeric placeholder="PIN for changes" autocomplete=off>
 </div>
 <div id=list></div>
</div>
<div class=card><div class=sec>
 <h2>Download a package from a URL</h2>
 <p>A long https address can be pasted here from another phone or computer; the recovery downloads the zip into Download/ and shows its SHA256 on the screen.</p>
 <form id=urlform><input id=url type=url placeholder="https://example.com/ota/update.zip"><button class=primary>Download</button></form>
 <div id=msg></div>
</div></div>
<div class=sec><a class=log href=/logs>Download the exported logs (tar)</a></div>
</main>
<script>
const $=id=>document.getElementById(id);
let path=decodeURIComponent(new URLSearchParams(location.search).get('path')||'/');
const pin=()=>$('pin').value.trim();
const esc=p=>p.split('/').map(encodeURIComponent).join('/');
const here=p=>'/files/'+esc(p.replace(/^\//,''));
const head=()=>({'X-Skyward-Pin':pin()});
const say=t=>$('msg').textContent=t;
function size(n){if(n<1024)return n+' B';if(n<1048576)return (n/1024).toFixed(1)+' KB';if(n<1073741824)return (n/1048576).toFixed(1)+' MB';return (n/1073741824).toFixed(2)+' GB'}
function stamp(t){if(!t)return '';const d=new Date(t*1000);return d.toLocaleDateString()+' '+d.toLocaleTimeString([], {hour:'2-digit',minute:'2-digit'})}
function crumbs(p){const parts=p.split('/').filter(Boolean);let at='';let html='<a href=# data-p=/>/</a>';for(const s of parts){at+='/'+s;html+=' <span>/</span> <a href=# data-p="'+at+'">'+s+'</a>'}$('crumbs').innerHTML=html;
 $('crumbs').querySelectorAll('a').forEach(a=>a.onclick=e=>{e.preventDefault();go(a.dataset.p)})}
function row(e){const d=document.createElement('div');d.className='row';
 const i=document.createElement('div');i.className='icon';i.textContent=e.dir?'▣':'·';d.append(i);
 const n=document.createElement('a');n.className='name'+(e.dir?' dir':'');n.textContent=e.name;
 const full=(path==='/'?'':path)+'/'+e.name;
 n.onclick=()=>e.dir?go(full):(location.href=here(full));d.append(n);
 const s=document.createElement('div');s.className='size';s.textContent=e.dir?'':size(e.size);d.append(s);
 const t=document.createElement('div');t.className='date';t.textContent=stamp(e.mtime);d.append(t);
 if(!window.readOnly){
  const r=document.createElement('button');r.className='act';r.textContent='Rename';r.title='Rename';
  r.onclick=async()=>{const name=prompt('New name',e.name);if(!name||name===e.name)return;await act('rename',full,name)};d.append(r);
  const x=document.createElement('button');x.className='act';x.textContent='Delete';x.title='Delete';
  x.onclick=async()=>{if(!confirm('Delete '+e.name+'?'))return;await act('delete',full,'')};d.append(x);
 }
 return d}
async function go(p){path=p||'/';$('list').textContent='Loading…';
 try{const r=await fetch('/browse?path='+encodeURIComponent(path));if(!r.ok)throw new Error('HTTP '+r.status);const j=await r.json();
  window.readOnly=j.read_only;path=j.path;crumbs(path);
  const l=$('list');l.textContent='';if(!j.entries.length){const e=document.createElement('div');e.className='empty';e.textContent='This folder is empty';l.append(e)}
  j.entries.forEach(e=>l.append(row(e)));
  history.replaceState(null,'','?path='+encodeURIComponent(path));
 }catch(e){$('list').textContent='Could not read the folder: '+e.message}}
async function act(op,p,name){const b=new URLSearchParams({op,path:p,name});
 const r=await fetch('/action',{method:'POST',headers:head(),body:b});say(r.ok?'Done':('Failed: '+r.status+' '+(await r.text())));if(r.ok)go(path)}
$('files').onchange=async e=>{for(const f of e.target.files){const r=await fetch(here((path==='/'?'':path)+'/'+f.name),{method:'PUT',headers:head(),body:f});
  say(f.name+': '+(r.ok?'uploaded':'failed ('+r.status+')'))}e.target.value='';go(path)};
$('mkdir').onclick=async()=>{const name=prompt('Folder name');if(name)await act('mkdir',path,name)};
$('urlform').onsubmit=async e=>{e.preventDefault();const u=$('url').value.trim();if(!u){say('Paste an https address first');return}
 const r=await fetch('/download',{method:'POST',headers:head(),body:new URLSearchParams({url:u})});
 say(r.ok?'The recovery is downloading it':'Failed: '+r.status+' '+(await r.text()))};
const pre=new URLSearchParams(location.search).get('url');if(pre)$('url').value=pre;
fetch('/state').then(r=>r.json()).then(j=>{window.readOnly=j.read_only;$('meta').textContent=j.left+' s left · '+(j.read_only?'read only':'read and write')}).catch(()=>{});
go(path);
</script>
"#;

/// Turn `%xx` and `+` in a client's path or form field into what it meant.
pub fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = |b: u8| match b {
                    b'0'..=b'9' => Some(b - b'0'),
                    b'a'..=b'f' => Some(b - b'a' + 10),
                    b'A'..=b'F' => Some(b - b'A' + 10),
                    _ => None,
                };
                match (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                    (Some(hi), Some(lo)) => {
                        out.push((hi << 4) | lo);
                        i += 3;
                    }
                    _ => {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A JSON string, with everything a file name might hold made harmless.
pub fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A `name="value"` form field, or the whole body as one plain address.
pub fn form(body: &[u8], key: &str) -> Option<String> {
    let text = String::from_utf8_lossy(body);
    for part in text.split('&') {
        if let Some((k, v)) = part.split_once('=')
            && k == key
        {
            return Some(decode(v).trim().to_string());
        }
    }
    (!text.trim().is_empty()).then(|| text.trim().to_string())
}

/// Only a web address may be handed to the downloader: no `file:` and
/// nothing that could hide a second line or a control character.
pub fn url_ok(url: &str) -> bool {
    (url.starts_with("https://") || url.starts_with("http://"))
        && url.len() > 9
        && url.len() <= 4096
        && !url.chars().any(|c| c.is_control() || c == ' ')
        && url[url.find("://").unwrap_or(0) + 3..]
            .split('/')
            .next()
            .is_some_and(|host| host.contains('.') && !host.starts_with('.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_decoded_without_leaving_its_folder() {
        assert_eq!(decode("a%20b/%E4%B8%AD.zip"), "a b/中.zip");
        assert_eq!(decode("a+b.zip"), "a b.zip");
        assert_eq!(decode("a%2Fb"), "a/b");
        assert_eq!(decode("a%zz"), "a%zz");
    }

    #[test]
    fn a_json_string_cannot_break_out_of_its_quotes() {
        assert_eq!(json_string("a\"b\\c\n"), "\"a\\\"b\\\\c\\n\"");
    }

    #[test]
    fn a_form_field_or_a_plain_line_gives_the_address() {
        assert_eq!(form(b"url=https%3A%2F%2Fx.com%2Fa.zip", "url").as_deref(), Some("https://x.com/a.zip"));
        assert_eq!(form(b"https://x.com/a.zip", "url").as_deref(), Some("https://x.com/a.zip"));
        assert_eq!(form(b"", "url"), None);
    }

    #[test]
    fn only_a_web_address_is_asked_for() {
        assert!(url_ok("https://example.com/ota/update.zip?token=long"));
        assert!(url_ok("http://192.168.1.2/a.zip"));
        assert!(!url_ok("file:///etc/passwd"));
        assert!(!url_ok("https://example.com/a.zip\nX-Injected: 1"));
        assert!(!url_ok("https://"));
    }
}
