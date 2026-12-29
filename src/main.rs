use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Clone, Debug)]
struct OpenRuleSpec {
	url: Option<String>,
	mime: Option<String>,
	use_names: Vec<String>,
}

#[derive(Clone, Debug)]
struct OpenerSpec {
	run: String,
	desc: String,
}

struct Resolved {
	label: String,
	desc: String,
	run: String,
}

fn default_openers() -> HashMap<String, OpenerSpec> {
	let mut m = HashMap::new();
	for (name, run, desc) in [
		("edit", "${EDITOR:-vi} %s", "$EDITOR"),
		("play", "xdg-open %s1", "Play"),
		("open", "xdg-open %s1", "Open"),
		("reveal", "xdg-open %d1", "Reveal"),
		("extract", "ya pub extract --list %s", "Extract here"),
	] {
		m.insert(
			name.to_string(),
			OpenerSpec { run: run.into(), desc: desc.into() },
		);
	}
	m
}

fn default_open_rules() -> Vec<OpenRuleSpec> {
	let raw: Vec<(&str, Option<&str>, &str)> = vec![
		("mime", Some("folder/*"), "edit,open,reveal"),
		("mime", Some("text/*"), "edit,reveal"),
		("mime", Some("image/*"), "open,reveal"),
		("mime", Some("{audio,video}/*"), "play,reveal"),
		(
			"mime",
			Some("application/{json,ndjson,javascript,wine-extension-ini}"),
			"edit,reveal",
		),
		(
			"mime",
			Some("application/{zip,rar,7z*,tar,gzip,xz,zstd,bzip*,lzma,compress,archive,cpio,arj,xar,ms-cab*}"),
			"extract,reveal",
		),
		("mime", Some("inode/empty"), "edit,reveal"),
		("url", Some("*"), "open,reveal"),
	];
	raw
		.into_iter()
		.map(|(k, pat, use_str)| OpenRuleSpec {
			url: if k == "url" { pat.map(str::to_string) } else { None },
			mime: if k == "mime" { pat.map(str::to_string) } else { None },
			use_names: use_str.split(',').map(|s| s.trim().to_string()).collect(),
		})
		.collect()
}

fn parse_rule(t: &toml::value::Table) -> Option<OpenRuleSpec> {
	let url = t.get("url").and_then(|v| v.as_str()).map(str::to_string);
	let mime = t.get("mime").and_then(|v| v.as_str()).map(str::to_string);
	if url.is_none() && mime.is_none() {
		return None;
	}
	let use_names = match t.get("use") {
		Some(toml::Value::String(s)) => vec![s.clone()],
		Some(toml::Value::Array(arr)) => {
			arr.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()
		}
		_ => return None,
	};
	if use_names.is_empty() {
		return None;
	}
	Some(OpenRuleSpec { url, mime, use_names })
}

fn rule_vec_from_toml(v: Option<&toml::Value>) -> Option<Vec<OpenRuleSpec>> {
	let arr = v?.as_array()?;
	Some(arr.iter().filter_map(|x| x.as_table().and_then(parse_rule)).collect())
}

fn system_matches(val: Option<&toml::Value>) -> bool {
	match val.and_then(|v| v.as_str()) {
		None => true,
		Some("linux") | Some("unix") => true,
		_ => false,
	}
}

fn load_yazi_config(config_path: &Path) -> (Vec<OpenRuleSpec>, HashMap<String, OpenerSpec>) {
	let mut openers = default_openers();
	let mut base_rules = default_open_rules();
	let mut prepend = Vec::new();
	let mut append = Vec::new();
	let mut has_fallback = true;

	if let Ok(text) = fs::read_to_string(config_path) {
		if let Ok(val) = text.parse::<toml::Value>() {
			if let Some(op_t) = val.get("opener").and_then(|v| v.as_table()) {
				for (name, spec_v) in op_t {
					let arr = match spec_v.as_array() {
						Some(a) => a,
						None => continue,
					};
					for item in arr {
						if let Some(t) = item.as_table() {
							if !system_matches(t.get("for")) {
								continue;
							}
							if let Some(run) = t.get("run").and_then(|v| v.as_str()) {
								let desc = t
									.get("desc")
									.and_then(|v| v.as_str())
									.unwrap_or(run)
									.to_string();
								openers.insert(name.clone(), OpenerSpec { run: run.into(), desc });
							}
							break;
						}
					}
				}
			}
			if let Some(open_t) = val.get("open").and_then(|v| v.as_table()) {
				if let Some(custom_base) = rule_vec_from_toml(open_t.get("rules")) {
					base_rules = custom_base;
					has_fallback = false;
				}
				prepend = rule_vec_from_toml(open_t.get("prepend_rules")).unwrap_or_default();
				append = rule_vec_from_toml(open_t.get("append_rules")).unwrap_or_default();
			}
		}
	}

	let mut rules = Vec::new();
	rules.extend(prepend);
	if has_fallback && !base_rules.is_empty() {
		let fallback_idx = base_rules
			.iter()
			.position(|r| r.url.as_deref() == Some("*") && r.mime.is_none());
		if let Some(idx) = fallback_idx {
			rules.extend(base_rules[..idx].iter().cloned());
			rules.extend(append);
			rules.extend(base_rules[idx..].iter().cloned());
			return (rules, openers);
		}
	}
	rules.extend(base_rules);
	rules.extend(append);
	(rules, openers)
}

fn expand_braces(pat: &str) -> Vec<String> {
	if let Some(start) = pat.find('{') {
		if let Some(rel_end) = pat[start..].find('}') {
			let end = start + rel_end;
			let inner = &pat[start + 1..end];
			let pre = &pat[..start];
			let post = &pat[end + 1..];
			let mut out = Vec::new();
			for part in inner.split(',') {
				let combined = format!("{}{}{}", pre, part, post);
				out.extend(expand_braces(&combined));
			}
			return out;
		}
	}
	vec![pat.to_string()]
}

fn wildcard_match(pat: &str, text: &str) -> bool {
	let p: Vec<char> = pat.to_lowercase().chars().collect();
	let t: Vec<char> = text.to_lowercase().chars().collect();
	wildcard_rec(&p, &t)
}

fn wildcard_rec(p: &[char], t: &[char]) -> bool {
	if p.is_empty() {
		return t.is_empty();
	}
	if p[0] == '*' {
		if p.len() > 1 && p[1] == '*' {
			return wildcard_rec(&p[2..], t) || (!t.is_empty() && wildcard_rec(p, &t[1..]));
		}
		return wildcard_rec(&p[1..], t) || (!t.is_empty() && wildcard_rec(p, &t[1..]));
	}
	if t.is_empty() {
		return false;
	}
	if p[0] == '?' || p[0] == t[0] {
		return wildcard_rec(&p[1..], &t[1..]);
	}
	false
}

fn mime_matches(pat: &str, mime: &str) -> bool {
	expand_braces(pat).iter().any(|p| wildcard_match(p, mime))
}

fn url_matches(pat: &str, path: &str, is_dir: bool) -> bool {
	let name = Path::new(path)
		.file_name()
		.map(|s| s.to_string_lossy().to_string())
		.unwrap_or_else(|| path.to_string());
	let target = if !is_dir && !pat.contains('/') {
		// yazi URL glob without '/' matches basename or full path
		expand_braces(pat)
			.iter()
			.any(|p| wildcard_match(p, &name) || wildcard_match(p, path))
	} else {
		false
	};
	target || expand_braces(pat).iter().any(|p| wildcard_match(p, path))
}

fn detect_mime(path: &Path, is_dir: bool) -> String {
	if is_dir {
		return "folder/local".to_string();
	}
	if let Ok(meta) = fs::metadata(path) {
		if meta.len() == 0 {
			return "inode/empty".to_string();
		}
	}
	if let Ok(out) = Command::new("file")
		.arg("-b")
		.arg("--mime-type")
		.arg("--")
		.arg(path)
		.stdin(Stdio::null())
		.output()
	{
		if out.status.success() {
			let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
			if !s.is_empty() {
				return s;
			}
		}
	}
	"application/octet-stream".to_string()
}

fn default_config_path() -> PathBuf {
	if let Ok(xdg) = env::var("XDG_CONFIG_HOME") {
		if !xdg.is_empty() {
			return Path::new(&xdg).join("yazi/yazi.toml");
		}
	}
	let home = env::var("HOME").unwrap_or_else(|_| ".".into());
	Path::new(&home).join(".config/yazi/yazi.toml")
}

fn resolve_path(path_str: &str, config_path: &Path) -> Option<(Resolved, String)> {
	let path = Path::new(path_str);
	let is_dir = path.is_dir();
	if !is_dir && !path.exists() {
		return None;
	}
	let mime = detect_mime(path, is_dir);
	let path_lossy = path.to_string_lossy().to_string();

	let (rules, openers) = load_yazi_config(config_path);
	for rule in &rules {
		if let Some(mp) = &rule.mime {
			if !mime_matches(mp, &mime) {
				continue;
			}
		}
		if let Some(up) = &rule.url {
			if !url_matches(up, &path_lossy, is_dir) {
				continue;
			}
		}
		for name in &rule.use_names {
			if let Some(op) = openers.get(name) {
				return Some((
					Resolved {
						label: if op.desc.is_empty() { op.run.clone() } else { op.desc.clone() },
						desc: op.desc.clone(),
						run: op.run.clone(),
					},
					mime.clone(),
				));
			}
		}
	}
	None
}

struct DesktopEntry {
	name_zh: Option<String>,
	name_zh_generic: Option<String>,
	name: Option<String>,
	exec_bin: Option<String>,
}

fn parse_exec_bin(exec: &str) -> Option<String> {
	let s = exec.trim_start();
	if s.is_empty() {
		return None;
	}
	let first = if let Some(rest) = s.strip_prefix('"') {
		rest.split('"').next().unwrap_or(rest)
	} else if let Some(rest) = s.strip_prefix('\'') {
		rest.split('\'').next().unwrap_or(rest)
	} else {
		s.split_whitespace().next().unwrap_or("")
	};
	let clean = first.trim_matches('"').trim_matches('\'');
	if clean.is_empty() || clean.starts_with('%') {
		return None;
	}
	Some(clean.rsplit('/').next().unwrap_or(clean).to_string())
}

fn parse_desktop_entry(text: &str) -> DesktopEntry {
	let mut d = DesktopEntry { name_zh: None, name_zh_generic: None, name: None, exec_bin: None };
	let mut in_entry = false;
	for raw in text.lines() {
		let line = raw.trim();
		if line.starts_with('[') {
			in_entry = line == "[Desktop Entry]";
			continue;
		}
		if !in_entry || line.is_empty() || line.starts_with('#') {
			continue;
		}
		if let Some((k, v)) = line.split_once('=') {
			let k = k.trim();
			let v = v.trim();
			match k {
				"Name[zh_CN]" if d.name_zh.is_none() => d.name_zh = Some(v.to_string()),
				"Name[zh]" if d.name_zh_generic.is_none() => d.name_zh_generic = Some(v.to_string()),
				"Name" if d.name.is_none() => d.name = Some(v.to_string()),
				"Exec" if d.exec_bin.is_none() => d.exec_bin = parse_exec_bin(v),
				_ => {}
			}
		}
	}
	d
}

fn application_dirs() -> Vec<PathBuf> {
	let home = env::var("HOME").unwrap_or_default();
	let mut dirs: Vec<PathBuf> = Vec::new();
	let mut push = |p: PathBuf| {
		if !dirs.contains(&p) {
			dirs.push(p);
		}
	};
	if let Ok(xdg) = env::var("XDG_DATA_HOME") {
		if !xdg.is_empty() {
			push(Path::new(&xdg).join("applications"));
		}
	}
	if !home.is_empty() {
		push(Path::new(&home).join(".local/share/applications"));
	}
	if let Ok(data_dirs) = env::var("XDG_DATA_DIRS") {
		for d in data_dirs.split(':').filter(|s| !s.is_empty()) {
			push(Path::new(d).join("applications"));
		}
	}
	for p in [
		"/usr/local/share/applications",
		"/usr/share/applications",
		"/var/lib/flatpak/exports/share/applications",
		"/var/lib/snapd/desktop/applications",
	] {
		push(PathBuf::from(p));
	}
	if !home.is_empty() {
		push(Path::new(&home).join(".local/share/flatpak/exports/share/applications"));
	}
	dirs
}

fn add_mime_variant(cands: &mut Vec<String>, m: &str) {
	let m = m.trim();
	if m.is_empty() || m == "application/octet-stream" {
		return;
	}
	let m = if m.starts_with("folder/") { "inode/directory" } else { m };
	if !cands.iter().any(|c| c == m) {
		cands.push(m.to_string());
	}
	if let Some(rest) = m.strip_prefix("application/openxmlformats-") {
		let v = format!("application/vnd.openxmlformats-{rest}");
		if !cands.iter().any(|c| c == &v) {
			cands.push(v);
		}
	} else if let Some(rest) = m.strip_prefix("application/vnd.openxmlformats-") {
		let v = format!("application/openxmlformats-{rest}");
		if !cands.iter().any(|c| c == &v) {
			cands.push(v);
		}
	}
}

fn build_mime_candidates(mime: &str, extra: &[String]) -> Vec<String> {
	let mut cands = Vec::new();
	add_mime_variant(&mut cands, mime);
	for m in extra {
		add_mime_variant(&mut cands, m);
	}
	cands
}

fn mimeapps_files() -> Vec<PathBuf> {
	let home = env::var("HOME").unwrap_or_default();
	let mut files: Vec<PathBuf> = Vec::new();
	let mut push = |p: PathBuf| {
		if !files.contains(&p) {
			files.push(p);
		}
	};

	let cfg_home = env::var("XDG_CONFIG_HOME").unwrap_or_else(|_| format!("{home}/.config"));
	let data_home = env::var("XDG_DATA_HOME").unwrap_or_else(|_| format!("{home}/.local/share"));
	if !cfg_home.is_empty() {
		push(Path::new(&cfg_home).join("mimeapps.list"));
	}
	if !data_home.is_empty() {
		push(Path::new(&data_home).join("applications/mimeapps.list"));
		push(Path::new(&data_home).join("applications/defaults.list"));
	}

	let cfg_dirs = env::var("XDG_CONFIG_DIRS").unwrap_or_else(|_| "/etc/xdg".to_string());
	for d in cfg_dirs.split(':').filter(|s| !s.is_empty()) {
		push(Path::new(d).join("mimeapps.list"));
	}
	let data_dirs = env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".to_string());
	for d in data_dirs.split(':').filter(|s| !s.is_empty()) {
		push(Path::new(d).join("applications/mimeapps.list"));
		push(Path::new(d).join("applications/defaults.list"));
	}
	for p in [
		"/etc/xdg/mimeapps.list",
		"/usr/local/share/applications/mimeapps.list",
		"/usr/share/applications/mimeapps.list",
	] {
		push(PathBuf::from(p));
	}
	files
}

fn parse_mimeapps_into(text: &str, section_idx: u8, out: &mut HashMap<String, Vec<String>>) {
	let mut cur_section = 0u8;
	for raw in text.lines() {
		let line = raw.trim();
		if line.starts_with('[') {
			cur_section = match line {
				"[Default Applications]" => 1,
				"[Added Associations]" => 2,
				_ => 0,
			};
			continue;
		}
		if cur_section != section_idx || line.is_empty() || line.starts_with('#') {
			continue;
		}
		if let Some((k, v)) = line.split_once('=') {
			let key = k.trim();
			let ids: Vec<String> = v
				.split(';')
				.map(str::trim)
				.filter(|s| s.ends_with(".desktop"))
				.map(str::to_string)
				.collect();
			if !ids.is_empty() {
				let entry = out.entry(key.to_string()).or_default();
				for id in ids {
					if !entry.contains(&id) {
						entry.push(id);
					}
				}
			}
		}
	}
}

fn load_mimeapps_map() -> HashMap<String, Vec<String>> {
	let mut map: HashMap<String, Vec<String>> = HashMap::new();
	let files: Vec<String> = mimeapps_files()
		.iter()
		.filter_map(|p| fs::read_to_string(p).ok())
		.collect();
	for text in &files {
		parse_mimeapps_into(text, 1, &mut map);
	}
	for text in &files {
		parse_mimeapps_into(text, 2, &mut map);
	}
	map
}

fn extension_mimes(ext: &str) -> Vec<String> {
	if ext.is_empty() || !ext.chars().all(|c| c.is_ascii_alphanumeric()) {
		return Vec::new();
	}
	let home = env::var("HOME").unwrap_or_default();
	let target = format!("*.{}", ext.to_lowercase());
	let mut weighted: Vec<(u32, String)> = Vec::new();
	let mut plain: Vec<String> = Vec::new();

	let mut dirs: Vec<PathBuf> = Vec::new();
	if !home.is_empty() {
		dirs.push(Path::new(&home).join(".local/share/mime"));
	}
	for p in ["/usr/local/share/mime", "/usr/share/mime"] {
		dirs.push(PathBuf::from(p));
	}

	for d in &dirs {
		if let Ok(text) = fs::read_to_string(d.join("globs2")) {
			for line in text.lines() {
				if line.starts_with('#') {
					continue;
				}
				if let Some((w, rest)) = line.split_once(':') {
					if let Some((mime, glob)) = rest.split_once(':') {
						if glob.to_lowercase() == target {
							let weight = w.trim().parse::<u32>().unwrap_or(50);
							weighted.push((weight, mime.trim().to_string()));
						}
					}
				}
			}
		}
	}
	weighted.sort_by(|a, b| b.0.cmp(&a.0));
	let mut out: Vec<String> = Vec::new();
	for (_, m) in weighted {
		if !out.contains(&m) {
			out.push(m);
		}
	}
	for d in &dirs {
		if let Ok(text) = fs::read_to_string(d.join("globs")) {
			for line in text.lines() {
				if line.starts_with('#') {
					continue;
				}
				if let Some((mime, glob)) = line.split_once(':') {
					if glob.to_lowercase() == target {
						let m = mime.trim().to_string();
						if !out.contains(&m) && !plain.contains(&m) {
							plain.push(m.clone());
							out.push(m);
						}
					}
				}
			}
		}
	}
	out
}

fn desktop_name_for_id(desktop_id: &str) -> Option<(String, String)> {
	if desktop_id.contains("..") || desktop_id.starts_with('/') {
		return None;
	}
	let alt_id = desktop_id.replace('-', "/");
	for dir in application_dirs() {
		let p1 = dir.join(desktop_id);
		let p2 = dir.join(&alt_id);
		for p in [p1, p2] {
			if let Ok(text) = fs::read_to_string(&p) {
				let d = parse_desktop_entry(&text);
				if let Some(nm) = d.name_zh.or(d.name_zh_generic).or(d.name) {
					if !nm.is_empty() {
						return Some((nm, d.exec_bin.unwrap_or_default()));
					}
				}
			}
		}
	}
	None
}

fn lookup_system_default(mime: &str, path: Option<&str>) -> Option<(String, String, String)> {
	let mut ext_list = Vec::new();
	if let Some(p) = path {
		let clean = p.strip_prefix("local://").unwrap_or(p);
		let fname = clean.rsplit('/').next().unwrap_or(clean);
		if let Some((_, ext)) = fname.rsplit_once('.') {
			if !ext.is_empty() && ext.len() < 10 {
				ext_list = extension_mimes(ext);
			}
		}
	}
	let candidates = build_mime_candidates(mime, &ext_list);
	if candidates.is_empty() {
		return None;
	}
	let apps = load_mimeapps_map();
	for cand in &candidates {
		if let Some(ids) = apps.get(cand) {
			for id in ids.iter().take(3) {
				if let Some((nm, bin)) = desktop_name_for_id(id) {
					return Some((nm, bin, cand.clone()));
				}
			}
		}
	}
	None
}

fn mime_category(mime: &str) -> (&'static str, &'static str) {
	let m = mime.to_lowercase();
	if m.starts_with("folder/") || m == "inode/directory" {
		("目录", "\u{f07b}")
	} else if m.contains("spreadsheet") || m.contains("ms-excel") || m.contains("ms-excel.addin") {
		("表格", "\u{f1c3}")
	} else if m.contains("presentation") || m.contains("ms-powerpoint") {
		("演示", "\u{f1c4}")
	} else if m.contains("pdf") {
		("PDF", "\u{f1c1}")
	} else if m.contains("wordprocessing") || m.contains("msword") || m.contains("officedocument.word") {
		("文档", "\u{f1c2}")
	} else if m.starts_with("image/") {
		("图片", "\u{f1c5}")
	} else if m.starts_with("video/") {
		("视频", "\u{f1c8}")
	} else if m.starts_with("audio/") {
		("音频", "\u{f1c7}")
	} else if m.starts_with("text/") || m.contains("json") {
		("文本", "\u{f15c}")
	} else {
		("打开", "\u{f016}")
	}
}

fn ext_category(path: &str) -> (&'static str, &'static str) {
	let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
	let ext = name.rsplit('.').next().unwrap_or("");
	match ext {
		"xls" | "xlsx" | "xlsm" | "xlt" | "xltx" | "csv" | "et" => ("表格", "\u{f1c3}"),
		"doc" | "docx" | "docm" | "wps" => ("文档", "\u{f1c2}"),
		"ppt" | "pptx" | "pptm" | "dps" => ("演示", "\u{f1c4}"),
		"pdf" => ("PDF", "\u{f1c1}"),
		"png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" => ("图片", "\u{f1c5}"),
		"mp4" | "mkv" | "avi" | "mov" | "webm" => ("视频", "\u{f1c8}"),
		"mp3" | "flac" | "wav" | "ogg" => ("音频", "\u{f1c7}"),
		_ => ("打开", "\u{f016}"),
	}
}

fn system_default_for(
	run: &str,
	mime: Option<&str>,
	path: Option<&str>,
) -> Option<(String, String, String)> {
	if command_basename(run) != "xdg-open" {
		return None;
	}
	let (nm, _bin, resolved_mime) = lookup_system_default(mime.unwrap_or(""), path)?;
	let (mut cat, mut icon) = mime_category(&resolved_mime);
	if cat == "打开" {
		if let Some(p) = path {
			let (ec, ei) = ext_category(p);
			if ec != "打开" {
				cat = ec;
				icon = ei;
			}
		}
	}
	Some((cat.to_string(), icon.to_string(), nm))
}

fn hex_to_rgb(hex: &str) -> Option<(u8, u8, u8)> {
	let h = hex.trim().trim_start_matches('#');
	if h.len() != 6 {
		return None;
	}
	let r = u8::from_str_radix(&h[0..2], 16).ok()?;
	let g = u8::from_str_radix(&h[2..4], 16).ok()?;
	let b = u8::from_str_radix(&h[4..6], 16).ok()?;
	Some((r, g, b))
}

struct StyleSpec {
	icon: &'static str,
	bg: &'static str,
	fg: &'static str,
	kind: &'static str,
}

fn style_for(label: &str, run: &str, explicit_kind: Option<&str>) -> StyleSpec {
	let r = run.to_lowercase();
	let l = label.to_lowercase();
	let kind = match explicit_kind {
		Some(k) if !k.is_empty() => k.to_string(),
		_ if r.contains("nvim") || r.split_whitespace().any(|t| t == "vim" || t.ends_with("/vim")) || l.contains("nvim") || l.contains("vim") => "editor".into(),
		_ if r.contains("chrome") => "chrome".into(),
		_ if r.contains("firefox") => "firefox".into(),
		_ if l.contains("浏览器") || l.contains("browser") => "browser".into(),
		_ if r.contains("ouch") || l.contains("解压") || l.contains("extract") => "archive".into(),
		_ if l == "play" || l.contains("播放") || r.contains("mpv") || r.contains("vlc") => "media".into(),
		_ => "open".into(),
	};
	match kind.as_str() {
		"editor" => StyleSpec { icon: "\u{e62b}", bg: "#b8bb26", fg: "#1d2021", kind: "editor" },
		"chrome" => StyleSpec { icon: "\u{f268}", bg: "#83a598", fg: "#1d2021", kind: "chrome" },
		"firefox" => StyleSpec { icon: "\u{f269}", bg: "#fe8019", fg: "#1d2021", kind: "firefox" },
		"browser" => StyleSpec { icon: "\u{f0ac}", bg: "#83a598", fg: "#1d2021", kind: "browser" },
		"archive" => StyleSpec { icon: "\u{f187}", bg: "#fabd2f", fg: "#1d2021", kind: "archive" },
		"media" => StyleSpec { icon: "\u{f04b}", bg: "#d3869b", fg: "#1d2021", kind: "media" },
		"folder" => StyleSpec { icon: "\u{f07b}", bg: "#fe8019", fg: "#1d2021", kind: "folder" },
		_ => StyleSpec { icon: "\u{f016}", bg: "#8ec07c", fg: "#1d2021", kind: "open" },
	}
}

fn clean_label(s: &str, strip_prefix: Option<&str>) -> String {
	let mut out = s.trim().to_string();
	if let Some(sp) = strip_prefix {
		if !sp.is_empty() {
			if let Some(rest) = out.strip_prefix(sp) {
				out = rest.trim_start().to_string();
			}
		}
	}
	out
}

struct RenderOpts {
	label: String,
	run: String,
	mime: Option<String>,
	path: Option<String>,
	icon: Option<String>,
	bg: Option<String>,
	fg: Option<String>,
	style: String,
	plain: bool,
	kind: Option<String>,
	strip_prefix: Option<String>,
}

fn command_basename(run: &str) -> String {
	for tok in run.split_whitespace() {
		if tok.starts_with('$') || tok.contains('=') && !tok.starts_with('/') {
			continue;
		}
		let base = tok.rsplit('/').next().unwrap_or(tok);
		let clean = base.trim_matches('"').trim_matches('\'');
		if !clean.is_empty() {
			return clean.to_string();
		}
	}
	"xdg-open".to_string()
}

fn chain_category(kind: &str) -> (&'static str, &'static str) {
	match kind {
		"editor" => ("编辑", "\u{e62b}"),
		"chrome" => ("Chrome", "\u{f268}"),
		"firefox" => ("Firefox", "\u{f269}"),
		"browser" => ("浏览器", "\u{f0ac}"),
		"archive" => ("解压", "\u{f187}"),
		"media" => ("播放", "\u{f04b}"),
		"folder" => ("目录", "\u{f07b}"),
		_ => ("打开", "\u{f016}"),
	}
}

fn build_segment(o: &RenderOpts) -> (String, String, &'static str) {
	let st = style_for(&o.label, &o.run, o.kind.as_deref());
	let sys_app = system_default_for(&o.run, o.mime.as_deref(), o.path.as_deref());

	if o.style == "chain" {
		let (cat, default_icon, second) = match &sys_app {
			Some((c, ic, app_name)) => (c.as_str(), ic.as_str(), app_name.clone()),
			None => {
				let (c, ic) = chain_category(st.kind);
				(c, ic, command_basename(&o.run))
			}
		};
		let icon = o.icon.as_deref().unwrap_or(default_icon);
		let plain = format!("{cat} {second}");
		if o.plain {
			return (plain.clone(), plain, st.kind);
		}
		let c1 = o.bg.as_deref().unwrap_or("#fe8019");
		let c2 = "#458588";
		let (r1, g1, b1) = hex_to_rgb(c1).unwrap_or((254, 128, 25));
		let (r2, g2, b2) = hex_to_rgb(c2).unwrap_or((69, 133, 136));

		let seg1_text = if icon.is_empty() {
			format!(" {} ", cat)
		} else {
			format!(" {} {} ", icon, cat)
		};
		let seg = format!(
			"\x1b[38;2;{r1};{g1};{b1}m\u{e0b6}\
\x1b[48;2;{r1};{g1};{b1}m\x1b[38;2;29;32;33m{seg1_text}\
\x1b[38;2;{r1};{g1};{b1}m\x1b[48;2;{r2};{g2};{b2}m\u{e0b0}\
\x1b[38;2;251;241;199m {second} \
\x1b[0m\x1b[38;2;{r2};{g2};{b2}m\u{e0b4}\x1b[0m"
		);
		return (seg, plain, st.kind);
	}

	let icon = o.icon.as_deref().unwrap_or(st.icon);
	let raw_label = sys_app.as_ref().map(|(_, _, n)| n.as_str()).unwrap_or(o.label.as_str());
	let label = clean_label(raw_label, o.strip_prefix.as_deref());
	let bg_hex = o.bg.as_deref().unwrap_or(st.bg);
	let fg_hex = o.fg.as_deref().unwrap_or(st.fg);

	if o.plain || o.style == "plain" {
		let text = if icon.is_empty() {
			label.clone()
		} else {
			format!("{} {}", icon, label)
		};
		return (text.clone(), text, st.kind);
	}

	let text_body = if icon.is_empty() {
		format!(" {} ", label)
	} else {
		format!(" {} {} ", icon, label)
	};

	let (br, bg_g, bb) = hex_to_rgb(bg_hex).unwrap_or((184, 187, 38));
	let (fr, fg_g, fb) = hex_to_rgb(fg_hex).unwrap_or((29, 32, 33));

	let segment = match o.style.as_str() {
		"rounded" => format!(
			"\x1b[38;2;{br};{bg_g};{bb}m\u{e0b6}\x1b[48;2;{br};{bg_g};{bb}m\x1b[38;2;{fr};{fg_g};{fb}m{text_body}\x1b[0m\x1b[38;2;{br};{bg_g};{bb}m\u{e0b4}\x1b[0m"
		),
		"right" => format!(
			"\x1b[48;2;{br};{bg_g};{bb}m\x1b[38;2;{fr};{fg_g};{fb}m{text_body}\x1b[0m\x1b[38;2;{br};{bg_g};{bb}m\u{e0b0}\x1b[0m"
		),
		_ => format!(
			"\x1b[38;2;{br};{bg_g};{bb}m\u{e0b2}\x1b[48;2;{br};{bg_g};{bb}m\x1b[38;2;{fr};{fg_g};{fb}m{text_body}\x1b[0m"
		),
	};
	let plain_text = if icon.is_empty() {
		label
	} else {
		format!("{} {}", icon, label)
	};
	(segment, plain_text, st.kind)
}

fn json_escape(s: &str) -> String {
	let mut out = String::with_capacity(s.len() + 8);
	for ch in s.chars() {
		match ch {
			'"' => out.push_str("\\\""),
			'\\' => out.push_str("\\\\"),
			'\n' => out.push_str("\\n"),
			'\r' => out.push_str("\\r"),
			'\t' => out.push_str("\\t"),
			c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
			c => out.push(c),
		}
	}
	out
}

fn print_usage() {
	println!(
		"opener - 默认打开方式提示（starship 风格分段渲染器 + 独立查询 CLI）

用法:
  opener render [选项]          渲染一个彩色分段（供 yazi 插件或脚本调用）
  opener resolve <PATH> [选项]  解析某文件的默认打开程序并渲染分段
  opener <PATH> [选项]          resolve 的简写

render 选项:
  --label <文本>      要显示的标签（默认 Open）
  --run <命令模板>    opener 的 run 命令（用于自动推断图标和配色）
  --mime <MIME类型>   文件 MIME；当 run 是 xdg-open 时据此查询系统默认应用（如 WPS Office）
  --path <文件路径>   文件路径；用于通过扩展名/filetype 补查系统 MIME（兼容 yazi 非标准 MIME 与 WPS 私有 MIME）
  --icon <图标>       覆盖默认图标
  --bg <#RRGGBB>      覆盖背景色
  --fg <#RRGGBB>      覆盖前景色
  --kind <类型>       指定配色类型：editor/browser/chrome/firefox/archive/media/folder/open
  --strip <前缀>      去掉标签开头的前缀（默认“使用 ”，传空字符串可关闭）
  --style <样式>      chain（多段链式：圆角起头+平滑过渡，默认）| powerline（左尖角）| right（右尖角）| rounded | plain
  --plain             只输出纯文字（图标 + 标签，无 ANSI 颜色与箭头）
  --json              以 JSON 输出（含 label/segment 等字段）

resolve 额外选项:
  --config <路径>     指定 yazi.toml 路径（默认 ~/.config/yazi/yazi.toml）"
	);
}

fn flag_value(args: &[String], i: &mut usize) -> Option<String> {
	if let Some(rest) = args[*i].strip_prefix("--") {
		if let Some((_, v)) = rest.split_once('=') {
			return Some(v.to_string());
		}
	}
	*i += 1;
	args.get(*i).cloned()
}

fn main() {
	let args: Vec<String> = env::args().skip(1).collect();
	if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
		print_usage();
		return;
	}
	if args[0] == "--version" || args[0] == "-V" {
		println!("opener {}", env!("CARGO_PKG_VERSION"));
		return;
	}

	let mut mode = "resolve".to_string();
	let mut positional: Vec<String> = Vec::new();
	let mut ro = RenderOpts {
		label: "Open".into(),
		run: String::new(),
		mime: None,
		path: None,
		icon: None,
		bg: None,
		fg: None,
		style: "chain".into(),
		plain: false,
		kind: None,
		strip_prefix: Some("使用 ".into()),
	};
	let mut as_json = false;
	let mut config_path = default_config_path();

	let mut i = 0;
	while i < args.len() {
		let a = &args[i];
		match a.as_str() {
			"render" | "resolve" if positional.is_empty() && mode == "resolve" && i == 0 => {
				mode = a.clone();
			}
			a if a == "--label" || a.starts_with("--label=") => {
				ro.label = flag_value(&args, &mut i).unwrap_or_default();
			}
			a if a == "--run" || a.starts_with("--run=") => {
				ro.run = flag_value(&args, &mut i).unwrap_or_default();
			}
			a if a == "--mime" || a.starts_with("--mime=") => {
				ro.mime = flag_value(&args, &mut i);
			}
			a if a == "--path" || a.starts_with("--path=") => {
				ro.path = flag_value(&args, &mut i);
			}
			a if a == "--icon" || a.starts_with("--icon=") => {
				ro.icon = flag_value(&args, &mut i);
			}
			a if a == "--bg" || a.starts_with("--bg=") => {
				ro.bg = flag_value(&args, &mut i);
			}
			a if a == "--fg" || a.starts_with("--fg=") => {
				ro.fg = flag_value(&args, &mut i);
			}
			a if a == "--kind" || a.starts_with("--kind=") => {
				ro.kind = flag_value(&args, &mut i);
			}
			a if a == "--strip" || a.starts_with("--strip=") => {
				ro.strip_prefix = flag_value(&args, &mut i);
			}
			a if a == "--style" || a.starts_with("--style=") => {
				ro.style = flag_value(&args, &mut i).unwrap_or_else(|| "powerline".into());
			}
			a if a == "--config" || a.starts_with("--config=") => {
				if let Some(v) = flag_value(&args, &mut i) {
					config_path = PathBuf::from(v);
				}
			}
			"--plain" => ro.plain = true,
			"--json" => as_json = true,
			_ if a.starts_with('-') => {
				eprintln!("未知参数: {}", a);
				std::process::exit(2);
			}
			_ => positional.push(a.clone()),
		}
		i += 1;
	}

	let mut desc = String::new();
	if mode == "resolve" {
		let path_arg = if positional.is_empty() {
			let mut input = String::new();
			let _ = io::stdin().read_to_string(&mut input);
			input.trim().to_string()
		} else {
			positional[0].clone()
		};
		match resolve_path(&path_arg, &config_path) {
			Some((r, m)) => {
				ro.label = r.label;
				ro.run = r.run;
				ro.mime = Some(m);
				ro.path = Some(path_arg.clone());
				desc = r.desc;
			}
			None => {
				eprintln!("未找到默认打开方式: {}", path_arg);
				std::process::exit(1);
			}
		}
	}

	let (segment, plain_text, kind) = build_segment(&ro);
	if as_json {
		println!(
			"{{\"label\":\"{}\",\"text\":\"{}\",\"kind\":\"{}\",\"run\":\"{}\",\"desc\":\"{}\",\"segment\":\"{}\"}}",
			json_escape(&clean_label(&ro.label, ro.strip_prefix.as_deref())),
			json_escape(&plain_text),
			kind,
			json_escape(&ro.run),
			json_escape(&desc),
			json_escape(&segment)
		);
	} else if ro.plain || ro.style == "plain" {
		println!("{}", plain_text);
	} else {
		println!("{}", segment);
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn brace_expansion_works() {
		let v = expand_braces("application/{zip,rar,7z*}");
		assert_eq!(v, vec!["application/zip", "application/rar", "application/7z*"]);
		assert!(mime_matches("application/{zip,rar,7z*}", "application/7z-compressed"));
		assert!(mime_matches("folder/*", "folder/local"));
		assert!(!mime_matches("text/*", "image/png"));
	}

	#[test]
	fn url_glob_matches_basename() {
		assert!(url_matches("*.html", "/tmp/dir/page.html", false));
		assert!(url_matches("*", "/tmp/dir/any file", false));
		assert!(!url_matches("*.html", "/tmp/dir/page.txt", false));
	}

	#[test]
	fn segment_contains_label_and_reset() {
		let ro = RenderOpts {
			label: "使用 Neovim 编辑".into(),
			run: "nvim %s".into(),
			mime: None,
			path: None,
			icon: None,
			bg: None,
			fg: None,
			style: "powerline".into(),
			plain: false,
			kind: None,
			strip_prefix: Some("使用 ".into()),
		};
		let (seg, plain, kind) = build_segment(&ro);
		assert!(seg.contains("Neovim 编辑"));
		assert!(seg.contains('\u{e0b2}'));
		assert!(seg.ends_with("\x1b[0m"));
		assert_eq!(plain, "\u{e62b} Neovim 编辑");
		assert_eq!(kind, "editor");
	}

	#[test]
	fn json_escapes_control_chars() {
		assert_eq!(json_escape("a\"b\\c\n"), "a\\\"b\\\\c\\n");
	}

	#[test]
	fn chain_renders_two_segments_with_transitions() {
		let ro = RenderOpts {
			label: "默认浏览器".into(),
			run: "xdg-open %s".into(),
			mime: None,
			path: None,
			icon: None,
			bg: None,
			fg: None,
			style: "chain".into(),
			plain: false,
			kind: None,
			strip_prefix: Some("使用 ".into()),
		};
		let (seg, plain, _) = build_segment(&ro);
		assert!(seg.contains("\u{e0b6}"));
		assert!(seg.contains("\u{e0b0}"));
		assert!(seg.contains("\u{e0b4}"));
		assert!(seg.contains("浏览器") && seg.contains("xdg-open"));
		assert_eq!(plain, "浏览器 xdg-open");
		assert_eq!(command_basename("ouch d -y --here %s"), "ouch");
	}

	#[test]
	fn mime_candidates_include_vnd_alias_and_filetype() {
		let extra = vec!["application/wps-office.xlsx".to_string()];
		let c = build_mime_candidates(
			"application/openxmlformats-officedocument.spreadsheetml.sheet",
			&extra,
		);
		assert_eq!(c[0], "application/openxmlformats-officedocument.spreadsheetml.sheet");
		assert!(c.contains(&"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_string()));
		assert!(c.contains(&"application/wps-office.xlsx".to_string()));
		assert!(c.len() == 3);

		let c2 = build_mime_candidates("application/octet-stream", &[]);
		assert!(c2.is_empty());
	}

	#[test]
	fn mimeapps_parser_respects_sections_and_order() {
		let text = "[Added Associations]\napplication/pdf=added.desktop;\n[Default Applications]\napplication/pdf=first.desktop;second.desktop;\napplication/test=a.desktop;\n";
		let mut m = HashMap::new();
		parse_mimeapps_into(text, 1, &mut m);
		parse_mimeapps_into(text, 2, &mut m);
		assert_eq!(m.get("application/pdf").unwrap(), &vec!["first.desktop", "second.desktop", "added.desktop"]);
	}

	#[test]
	fn desktop_parser_ignores_action_sections_and_prefers_zh() {
		let sample = "[Desktop Entry]\nName=WPS Spreadsheets\nName[zh_CN]=WPS 表格\nExec=/usr/bin/et %F\n\n[Desktop Action new-window]\nName=New Window\nName[zh_CN]=新窗口\nExec=/usr/bin/et --new\n";
		let d = parse_desktop_entry(sample);
		assert_eq!(d.name_zh.as_deref(), Some("WPS 表格"));
		assert_eq!(d.name.as_deref(), Some("WPS Spreadsheets"));
		assert_eq!(d.exec_bin.as_deref(), Some("et"));

		let cell = "[Desktop Entry]\nName=Pix\nExec=pix %U\n\n[Desktop Action new-window]\nName=New Window\n";
		let d2 = parse_desktop_entry(cell);
		assert_eq!(d2.name.as_deref(), Some("Pix"));
	}

	#[test]
	fn mime_category_maps_office_and_media() {
		assert_eq!(mime_category("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet").0, "表格");
		assert_eq!(mime_category("image/png").0, "图片");
		assert_eq!(mime_category("video/mp4").0, "视频");
		assert_eq!(mime_category("folder/local").0, "目录");
	}
}
