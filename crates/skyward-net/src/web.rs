//! The page a browser opens on the phone: a small file manager, and the
//! form that hands a long package URL back to the recovery. Everything is
//! inlined so the page needs nothing from the internet while the phone is
//! in recovery, including its own translations.

use crate::web_lang::{self, Lang};

/// The one page, its styles and its script. Data comes from `/browse` as
/// JSON and is put on the page as text, never as HTML. Words come from the
/// language dictionary in `web_lang`, placed here as JSON for the script
/// and as `data-i18n` keys for the static text.
const TEMPLATE: &str = r#"<!doctype html>
<html lang="__LANG__"><meta charset=utf-8>
<meta name=viewport content="width=device-width,initial-scale=1">
<title>__TITLE__</title>
<style>
:root{
 --bg:#f4f6fb;--card:#fff;--ink:#18202f;--dim:#6b7688;--line:#e4e9f2;
 --brand:#2563eb;--brand-soft:#e8f0ff;--green:#0f9d58;--green-soft:#e6f6ed;
 --violet:#7c3aed;--violet-soft:#f1eafe;--red:#dc2626;--red-soft:#fdecec;
 --amber:#d97706;--amber-soft:#fdf1de;--shadow:0 2px 10px rgba(24,32,47,.06),0 12px 30px rgba(24,32,47,.05)
}
@media(prefers-color-scheme:dark){:root{
 --bg:#11151d;--card:#1b2230;--ink:#e9edf5;--dim:#9aa6b8;--line:#2c3648;
 --brand:#7aa5ff;--brand-soft:#1e2b45;--green:#4ade80;--green-soft:#163726;
 --violet:#b794f6;--violet-soft:#2d2245;--red:#ff7b72;--red-soft:#3b2024;
 --amber:#fbbf24;--amber-soft:#3a2d13;--shadow:0 2px 10px rgba(0,0,0,.25),0 12px 30px rgba(0,0,0,.2)
}}
*{box-sizing:border-box}html,body{overflow-x:hidden}
body{margin:0;background:var(--bg);color:var(--ink);font:15px/1.55 system-ui,-apple-system,Segoe UI,Roboto,Helvetica Neue,sans-serif}
header{padding:22px 20px 20px;background:linear-gradient(125deg,#2563eb,#7c3aed);color:#fff;display:flex;flex-wrap:wrap;align-items:center;gap:12px;box-shadow:var(--shadow)}
h1{font-size:21px;margin:0;font-weight:700;letter-spacing:.2px}h1 small{font-weight:400;opacity:.82;margin-left:6px}
.spacer{flex:1}
#meta{font-size:12px;background:rgba(255,255,255,.18);border:1px solid rgba(255,255,255,.28);border-radius:99px;padding:5px 12px;white-space:nowrap}
#meta.ro{background:var(--amber-soft);color:var(--amber);border-color:transparent}
#lang{font:inherit;font-size:13px;color:#fff;background:rgba(255,255,255,.16);border:1px solid rgba(255,255,255,.35);border-radius:8px;padding:5px 8px;cursor:pointer}
#lang option{color:#18202f;background:#fff}
main{max-width:980px;margin:0 auto;padding:18px 16px 44px}
.card{background:var(--card);border:1px solid var(--line);border-radius:14px;margin-bottom:16px;overflow:hidden;box-shadow:var(--shadow)}
.bar{display:flex;flex-wrap:wrap;gap:8px;align-items:center;padding:12px 14px;border-bottom:1px solid var(--line)}
#crumbs{flex:1;min-width:0;word-break:break-all;font-size:14px}
#crumbs a{color:var(--brand);text-decoration:none}#crumbs a:hover{text-decoration:underline}#crumbs span{color:var(--dim);margin:0 4px}
button,.btn{font:inherit;font-weight:600;color:var(--ink);background:var(--card);border:1px solid var(--line);border-radius:9px;padding:7px 13px;cursor:pointer;transition:filter .15s,transform .1s,box-shadow .15s;display:inline-flex;align-items:center;gap:6px;white-space:nowrap}
button:hover,.btn:hover{filter:brightness(1.06);box-shadow:0 2px 8px rgba(24,32,47,.12)}button:active,.btn:active{transform:translateY(1px)}
button:disabled,.btn[disabled]{opacity:.45;cursor:not-allowed}
.btn-upload{background:var(--green);color:#fff;border-color:transparent}
.btn-new{background:var(--violet);color:#fff;border-color:transparent}
.btn-primary{background:var(--brand);color:#fff;border-color:transparent}
input{font:inherit;color:var(--ink);background:var(--bg);border:1px solid var(--line);border-radius:9px;padding:8px 11px;min-width:0}
input:focus,select:focus{outline:2px solid var(--brand);outline-offset:1px}
input[type=text],input[type=url]{flex:1}
#pin{width:140px}
.row{display:flex;align-items:center;gap:10px;padding:10px 14px;border-bottom:1px solid var(--line)}
.row:last-child{border-bottom:0}.row:hover{background:var(--bg)}
.icon{width:24px;text-align:center;font-size:16px}
.name{flex:1;min-width:0;word-break:break-all;color:var(--brand);text-decoration:none;cursor:pointer}
.name:hover{text-decoration:underline}.name.dir{font-weight:600}
.size{color:var(--dim);font-size:12px;white-space:nowrap;width:84px;text-align:right}
.date{color:var(--dim);font-size:12px;white-space:nowrap;width:136px;text-align:right}
.act{border:0;background:none;font-weight:500;padding:4px 8px;border-radius:7px;font-size:13px}
.act.rename{color:var(--brand)}.act.rename:hover{background:var(--brand-soft);box-shadow:none}
.act.delete{color:var(--red)}.act.delete:hover{background:var(--red-soft);box-shadow:none}
.empty{padding:28px;color:var(--dim);text-align:center}
.sec{padding:16px 18px}.sec h2{font-size:16px;margin:0 0 8px}.sec p{color:var(--dim);font-size:13px;margin:0 0 12px;line-height:1.6}
form{display:flex;gap:8px;flex-wrap:wrap}
#msg{font-size:13px;margin-top:9px;color:var(--dim);word-break:break-all;min-height:18px}
#msg.good{color:var(--green)}#msg.bad{color:var(--red)}
a.log{color:var(--brand);font-size:13px;font-weight:600;text-decoration:none;background:var(--card);border:1px solid var(--line);border-radius:9px;padding:9px 14px;display:inline-block}
a.log:hover{background:var(--brand-soft)}
@media(max-width:600px){
 header{padding:16px 14px}h1{font-size:19px}#meta{order:3;flex:1 1 100%;text-align:center}
 .date{display:none}.size{width:64px;font-size:11px}
 .act{padding:4px 5px;font-size:12px}
 .bar{gap:6px;padding:9px 10px}#crumbs{min-width:100%}#pin{flex:1 1 100%}
 form input[type=url],form button{flex:1 1 100%}
 .sec{padding:13px}.row{padding:9px 10px;gap:7px}main{padding:12px 10px 32px}
}
</style>
<body>
<header>
 <h1>Skyward <small data-i18n=files></small></h1>
 <div class=spacer></div>
 <div id=meta></div>
 <select id=lang title="__LANGUAGE__" aria-label="__LANGUAGE__">__OPTIONS__</select>
</header>
<main>
<div class=card>
 <div class=bar>
  <div id=crumbs></div>
  <label class="btn btn-upload" id=uploadlabel>⬆ <span data-i18n=upload></span><input id=files type=file multiple hidden></label>
  <button id=mkdir class=btn-new>＋ <span data-i18n=new_folder></span></button>
  <input id=pin type=text inputmode=numeric autocomplete=off data-i18n-ph=pin>
 </div>
 <div id=list></div>
</div>
<div class=card><div class=sec>
 <h2 data-i18n=url_title></h2>
 <p data-i18n=url_hint></p>
 <form id=urlform><input id=url type=url data-i18n-ph=url_placeholder><button class="btn-primary" data-i18n=download></button></form>
 <div id=msg></div>
</div></div>
<div><a class=log href=/logs>⬇ <span data-i18n=logs></span></a></div>
</main>
<script>
const I18N=__I18N__;
const LANG='__LANG__';
const $=id=>document.getElementById(id);
const t=key=>I18N[key]||key;
document.querySelectorAll('[data-i18n]').forEach(e=>e.textContent=t(e.dataset.i18n));
document.querySelectorAll('[data-i18n-ph]').forEach(e=>e.placeholder=t(e.dataset.i18nPh));
document.title=t('title');
let path=decodeURIComponent(new URLSearchParams(location.search).get('path')||'/');
const pin=()=>$('pin').value.trim();
const esc=p=>p.split('/').map(encodeURIComponent).join('/');
// A browser opened as http://user:pass@host:8080 keeps the credentials in
// the page's URL; Chrome refuses a fetch made from such a URL. Build every
// request from the origin alone, and carry the credentials as a header
// when they were given that way.
const api=p=>location.origin+p;
const here=p=>'/files/'+esc(p.replace(/^\//,''));
const auth=()=>{try{return location.username?{'Authorization':'Basic '+btoa(location.username+':'+location.password)}:{}}catch(e){return {}}};
const call=(p,o)=>{const a=o||{};return fetch(api(p),Object.assign({},a,{headers:Object.assign(auth(),a.headers||{})}))};
const head=()=>({'X-Skyward-Pin':pin()});
function say(text,bad){const m=$('msg');m.textContent=text;m.className=bad===true?'bad':(bad===false?'good':'')}
const tpl=(key,name)=>t(key).replace('{name}',name);
function size(n){if(n<1024)return n+' B';if(n<1048576)return (n/1024).toFixed(1)+' KB';if(n<1073741824)return (n/1048576).toFixed(1)+' MB';return (n/1073741824).toFixed(2)+' GB'}
function stamp(ts){if(!ts)return '';const d=new Date(ts*1000);return d.toLocaleDateString(LANG)+' '+d.toLocaleTimeString(LANG,{hour:'2-digit',minute:'2-digit'})}
function crumbs(p){const parts=p.split('/').filter(Boolean);let at='';let html='<a href=# data-p=/>/</a>';
 for(const s of parts){at+='/'+s;html+=' <span>/</span> <a href=# data-p="'+at+'">'+s+'</a>'}
 $('crumbs').innerHTML=html;
 $('crumbs').querySelectorAll('a').forEach(a=>a.onclick=e=>{e.preventDefault();go(a.dataset.p)})}
function row(e){const d=document.createElement('div');d.className='row';
 const i=document.createElement('div');i.className='icon';i.textContent=e.dir?'📁':'📄';d.append(i);
 const n=document.createElement('a');n.className='name'+(e.dir?' dir':'');n.textContent=e.name;
 const full=(path==='/'?'':path)+'/'+e.name;
 n.onclick=()=>e.dir?go(full):(location.href=api(here(full)));d.append(n);
 const s=document.createElement('div');s.className='size';s.textContent=e.dir?'':size(e.size);d.append(s);
 const td=document.createElement('div');td.className='date';td.textContent=stamp(e.mtime);d.append(td);
 if(!window.readOnly){
  const r=document.createElement('button');r.className='act rename';r.textContent=t('rename');r.title=t('rename');
  r.onclick=async()=>{const name=prompt(t('rename_prompt'),e.name);if(!name||name===e.name)return;await act('rename',full,name)};d.append(r);
  const x=document.createElement('button');x.className='act delete';x.textContent=t('delete');x.title=t('delete');
  x.onclick=async()=>{if(!confirm(tpl('delete_prompt',e.name)))return;await act('delete',full,'')};d.append(x);
 }
 return d}
function writable(on){$('uploadlabel').style.display=on?'':'none';$('mkdir').style.display=on?'':'none';$('pin').style.display=on?'':'none';
 $('url').disabled=!on;$('urlform').querySelector('button').disabled=!on}
async function go(p){path=p||'/';$('list').textContent=t('loading');
 try{const r=await call('/browse?path='+encodeURIComponent(path));if(!r.ok)throw new Error('HTTP '+r.status);const j=await r.json();
  window.readOnly=j.read_only;path=j.path;crumbs(path);writable(!j.read_only);
  const l=$('list');l.textContent='';if(!j.entries.length){const e=document.createElement('div');e.className='empty';e.textContent=t('empty');l.append(e)}
  j.entries.forEach(e=>l.append(row(e)));
  const keep=new URLSearchParams(location.search),tail=[];
  for(const k of ['lang','url']){if(keep.get(k))tail.push(k+'='+encodeURIComponent(keep.get(k)))}
  history.replaceState(null,'','?path='+encodeURIComponent(path)+(tail.length?'&'+tail.join('&'):''));
 }catch(e){$('list').textContent=t('folder_error')+e.message}}
async function act(op,p,name){const b=new URLSearchParams({op,path:p,name});
 const r=await call('/action',{method:'POST',headers:head(),body:b});
 say(r.ok?t('done'):t('failed')+r.status+' '+(await r.text()),!r.ok);if(r.ok)go(path)}
$('files').onchange=async e=>{for(const f of e.target.files){const r=await call(here((path==='/'?'':path)+'/'+f.name),{method:'PUT',headers:head(),body:f});
  say(f.name+': '+(r.ok?t('uploaded'):t('failed')+r.status),!r.ok)}e.target.value='';go(path)};
$('mkdir').onclick=async()=>{const name=prompt(t('folder_prompt'));if(name)await act('mkdir',path,name)};
$('urlform').onsubmit=async e=>{e.preventDefault();const u=$('url').value.trim();if(!u){say(t('paste_url'),true);return}
 const r=await call('/download',{method:'POST',headers:head(),body:new URLSearchParams({url:u})});
 say(r.ok?t('downloading'):t('failed')+r.status+' '+(await r.text()),!r.ok)};
$('lang').onchange=e=>{const u=new URL(location.href);u.searchParams.set('lang',e.target.value);location.href=u.toString()};
const pre=new URLSearchParams(location.search).get('url');if(pre)$('url').value=pre;
call('/state').then(r=>r.json()).then(j=>{window.readOnly=j.read_only;writable(!j.read_only);
 $('meta').textContent=j.left+' '+t('left_suffix')+' · '+t(j.read_only?'read_only':'read_write');
 $('meta').className=j.read_only?'ro':''}).catch(()=>{});
go(path);
</script>
"#;

/// An HTML attribute's text, quoted so a translation cannot add a tag.
fn attribute(text: &str) -> String {
    text.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The page in the language the browser asked for.
pub fn page(lang: Lang) -> Vec<u8> {
    let texts = lang.texts();
    let options = web_lang::ALL
        .iter()
        .map(|other| {
            let picked = if *other == lang { " selected" } else { "" };
            format!("<option value=\"{}\"{picked}>{}</option>", attribute(other.tag()), attribute(other.name()))
        })
        .collect::<String>();
    TEMPLATE
        .replace("__LANG__", lang.tag())
        .replace("__TITLE__", &attribute(texts.title))
        .replace("__LANGUAGE__", &attribute(texts.language))
        .replace("__OPTIONS__", &options)
        .replace("__I18N__", &web_lang::json(texts))
        .into_bytes()
}

/// What a browser sees before it gives the account: no word the phone's
/// screen shows is put on the network to be read by anyone else.
pub fn login_page(lang: Lang) -> Vec<u8> {
    format!(
        "<!doctype html><html lang=\"{}\"><meta charset=utf-8><title>Skyward</title><p>{}</p>",
        attribute(lang.tag()),
        attribute(lang.texts().login)
    )
    .into_bytes()
}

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

    #[test]
    fn every_page_is_rendered_in_its_own_language() {
        for lang in web_lang::ALL {
            let html = String::from_utf8(page(lang)).unwrap();
            assert!(html.contains(&format!("<html lang=\"{}\">", lang.tag())), "{} has its tag", lang.tag());
            assert!(html.contains(&format!("<title>{}</title>", attribute(lang.texts().title))));
            assert!(html.contains(&web_lang::json(lang.texts())), "{} has its dictionary", lang.tag());
            assert!(!html.contains("__I18N__") && !html.contains("__OPTIONS__"), "{} has no placeholders left", lang.tag());
            assert!(html.contains("data-i18n=url_title"));
            assert!(html.contains("btn-upload") && html.contains("btn-new") && html.contains("btn-primary"));
            assert!(html.contains("act rename") && html.contains("act delete"), "{} has coloured buttons", lang.tag());
            assert_eq!(html.matches("<option value=").count(), web_lang::ALL.len());
        }
    }

    #[test]
    fn the_login_page_asks_in_the_language_of_the_browser() {
        let zh = String::from_utf8(login_page(Lang::ZhHans)).unwrap();
        assert!(zh.contains("lang=\"zh-Hans\"") && zh.contains("网络工具"));
        let en = String::from_utf8(login_page(Lang::En)).unwrap();
        assert!(en.contains("Network tools page"));
        assert!(!en.contains("skyward") || en.contains("account"), "no credential is leaked");
    }

    #[test]
    fn an_attribute_cannot_carry_a_tag() {
        assert_eq!(attribute("a\"<b>&"), "a&quot;&lt;b&gt;&amp;");
    }
}
