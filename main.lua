--- @since 26.9.1

local function split_dirs(s)
	local out = {}
	if not s or s == "" then
		return out
	end
	for d in s:gmatch("[^:]+") do
		if d ~= "" then
			out[#out + 1] = d
		end
	end
	return out
end

local function push_unique(list, item)
	for i = 1, #list do
		if list[i] == item then
			return
		end
	end
	list[#list + 1] = item
end

local function trim(s)
	return (s:gsub("^%s+", ""):gsub("%s+$", ""))
end

local function truncate_utf8(s, max_chars)
	if not s or not max_chars or max_chars <= 0 then
		return s or ""
	end
	local n = utf8.len(s) or #s
	if n <= max_chars then
		return s
	end
	local b = utf8.offset(s, max_chars)
	return (b and s:sub(1, b - 1) or s) .. "…"
end

local function sig_of_hover()
	local tab = cx.active
	local h = tab and tab.current and tab.current.hovered
	if not h then
		return ""
	end
	return tostring(h.url) .. "\0" .. (h:mime() or "")
end

local function core_info_now()
	local tab = cx.active
	local h = tab and tab.current and tab.current.hovered
	if not h then
		return nil
	end
	local mime = h:mime() or ""
	local label, run_cmd = nil, nil
	local ok, it = pcall(function()
		return rt.open.rules:match({ file = h, mime = mime })
	end)
	if ok and it then
		for _, rule in pairs(it) do
			local use = rule.use or {}
			for i = 1, #use do
				local orules = rt.opener[use[i]]
				if orules then
					for _, op in pairs(orules:match()) do
						run_cmd = op.run or ""
						label = (op.desc and op.desc ~= "") and op.desc or (tostring(run_cmd):match("^%S+") or "")
						break
					end
				end
				if label then
					break
				end
			end
			break
		end
	end
	if not label then
		return nil
	end
	return {
		key = sig_of_hover(),
		label = label,
		run = tostring(run_cmd or ""),
		mime = mime,
		path = tostring(h.url),
	}
end

local read_core = ya.sync(core_info_now)

local function command_basename(run)
	for tok in tostring(run or ""):gmatch("%S+") do
		if tok:sub(1, 1) ~= "$" and not (tok:find("=", 1, true) and tok:sub(1, 1) ~= "/") then
			local clean = tok:gsub('^"', ""):gsub('"$', ""):gsub("^'", ""):gsub("'$", "")
			local base = clean:match("([^/]+)$") or clean
			if base ~= "" then
				return base
			end
		end
	end
	return "xdg-open"
end

local function mime_category(mime)
	local m = tostring(mime or ""):lower()
	if m:sub(1, 7) == "folder/" or m == "inode/directory" then
		return "目录", "\u{f07b}"
	elseif m:find("spreadsheet", 1, true) or m:find("ms-excel", 1, true) then
		return "表格", "\u{f1c3}"
	elseif m:find("presentation", 1, true) or m:find("ms-powerpoint", 1, true) then
		return "演示", "\u{f1c4}"
	elseif m:find("pdf", 1, true) then
		return "PDF", "\u{f1c1}"
	elseif m:find("wordprocessing", 1, true) or m:find("msword", 1, true) then
		return "文档", "\u{f1c2}"
	elseif m:sub(1, 6) == "image/" then
		return "图片", "\u{f1c5}"
	elseif m:sub(1, 6) == "video/" then
		return "视频", "\u{f1c8}"
	elseif m:sub(1, 6) == "audio/" then
		return "音频", "\u{f1c7}"
	elseif m:sub(1, 5) == "text/" or m:find("json", 1, true) then
		return "文本", "\u{f15c}"
	end
	return "打开", "\u{f016}"
end

local function ext_category(path)
	local fname = tostring(path or ""):lower():match("([^/]+)$") or ""
	local ext = fname:match("%.([^.]+)$") or ""
	if ext == "xls" or ext == "xlsx" or ext == "xlsm" or ext == "xlt" or ext == "xltx" or ext == "csv" or ext == "et" then
		return "表格", "\u{f1c3}"
	elseif ext == "doc" or ext == "docx" or ext == "docm" or ext == "wps" then
		return "文档", "\u{f1c2}"
	elseif ext == "ppt" or ext == "pptx" or ext == "pptm" or ext == "dps" then
		return "演示", "\u{f1c4}"
	elseif ext == "pdf" then
		return "PDF", "\u{f1c1}"
	elseif ext == "png" or ext == "jpg" or ext == "jpeg" or ext == "gif" or ext == "webp" or ext == "bmp" or ext == "svg" then
		return "图片", "\u{f1c5}"
	elseif ext == "mp4" or ext == "mkv" or ext == "avi" or ext == "mov" or ext == "webm" then
		return "视频", "\u{f1c8}"
	elseif ext == "mp3" or ext == "flac" or ext == "wav" or ext == "ogg" then
		return "音频", "\u{f1c7}"
	end
	return "打开", "\u{f016}"
end

local function chain_category(kind)
	if kind == "editor" then return "编辑", "\u{e62b}"
	elseif kind == "chrome" then return "Chrome", "\u{f268}"
	elseif kind == "firefox" then return "Firefox", "\u{f269}"
	elseif kind == "browser" then return "浏览器", "\u{f0ac}"
	elseif kind == "archive" then return "解压", "\u{f187}"
	elseif kind == "media" then return "播放", "\u{f04b}"
	elseif kind == "folder" then return "目录", "\u{f07b}" end
	return "打开", "\u{f016}"
end

local function detect_kind(label, run)
	local r = tostring(run or ""):lower()
	local l = tostring(label or ""):lower()
	if r:find("nvim", 1, true) or r:find("vim", 1, true) or l:find("nvim", 1, true) or l:find("vim", 1, true) then return "editor" end
	if r:find("chrome", 1, true) then return "chrome" end
	if r:find("firefox", 1, true) then return "firefox" end
	if l:find("浏览器", 1, true) or l:find("browser", 1, true) then return "browser" end
	if r:find("ouch", 1, true) or l:find("解压", 1, true) or l:find("extract", 1, true) then return "archive" end
	if l == "play" or l:find("播放", 1, true) or r:find("mpv", 1, true) or r:find("vlc", 1, true) then return "media" end
	return "open"
end

local function mimeapps_files()
	local home = os.getenv("HOME") or ""
	local files = {}
	local cfg_home = os.getenv("XDG_CONFIG_HOME") or (home .. "/.config")
	local data_home = os.getenv("XDG_DATA_HOME") or (home .. "/.local/share")
	push_unique(files, cfg_home .. "/mimeapps.list")
	push_unique(files, data_home .. "/applications/mimeapps.list")
	push_unique(files, data_home .. "/applications/defaults.list")
	for _, d in ipairs(split_dirs(os.getenv("XDG_CONFIG_DIRS") or "/etc/xdg")) do
		push_unique(files, d .. "/mimeapps.list")
	end
	for _, d in ipairs(split_dirs(os.getenv("XDG_DATA_DIRS") or "/usr/local/share:/usr/share")) do
		push_unique(files, d .. "/applications/mimeapps.list")
		push_unique(files, d .. "/applications/defaults.list")
	end
	for _, p in ipairs({ "/etc/xdg/mimeapps.list", "/usr/local/share/applications/mimeapps.list", "/usr/share/applications/mimeapps.list" }) do
		push_unique(files, p)
	end
	return files
end

local function parse_mimeapps_lines(lines, section_idx, map)
	local cur = 0
	for i = 1, #lines do
		local line = trim(lines[i])
		if line:sub(1, 1) == "[" then
			if line == "[Default Applications]" then cur = 1
			elseif line == "[Added Associations]" then cur = 2
			else cur = 0 end
		elseif cur == section_idx and line ~= "" and line:sub(1, 1) ~= "#" then
			local k, v = line:match("^([^=]+)=(.*)$")
			if k then
				k = trim(k)
				local entry = map[k]
				for id_raw in v:gmatch("[^;]+") do
					local clean_id = trim(id_raw)
					if clean_id:sub(-8) == ".desktop" then
						if not entry then
							entry = {}
							map[k] = entry
						end
						push_unique(entry, clean_id)
					end
				end
			end
		end
	end
end

local mimeapps_cache = { at = 0, map = nil }
local function get_mimeapps_map()
	local now = os.time()
	if mimeapps_cache.map and now - mimeapps_cache.at < 15 then
		return mimeapps_cache.map
	end
	local file_lines = {}
	for _, p in ipairs(mimeapps_files()) do
		local f = io.open(p, "r")
		if f then
			local lines = {}
			for line in f:lines() do
				lines[#lines + 1] = line
			end
			f:close()
			file_lines[#file_lines + 1] = lines
		end
	end
	local map = {}
	for _, lines in ipairs(file_lines) do
		parse_mimeapps_lines(lines, 1, map)
	end
	for _, lines in ipairs(file_lines) do
		parse_mimeapps_lines(lines, 2, map)
	end
	mimeapps_cache.at = now
	mimeapps_cache.map = map
	return map
end

local ext_mimes_cache = {}
local function get_ext_mimes(ext)
	ext = tostring(ext or ""):lower()
	if ext == "" or #ext >= 10 or not ext:match("^[%w]+$") then
		return {}
	end
	if ext_mimes_cache[ext] then
		return ext_mimes_cache[ext]
	end

	local home = os.getenv("HOME") or ""
	local dirs = {}
	if home ~= "" then
		dirs[#dirs + 1] = home .. "/.local/share/mime"
	end
	dirs[#dirs + 1] = "/usr/local/share/mime"
	dirs[#dirs + 1] = "/usr/share/mime"
	local target = "*." .. ext
	local weighted = {}
	for _, d in ipairs(dirs) do
		local f = io.open(d .. "/globs2", "r")
		if f then
			for line in f:lines() do
				if line:sub(1, 1) ~= "#" then
					local w, mime, glob = line:match("^(%d+):([^:]+):(.+)$")
					if mime and glob and glob:lower() == target then
						weighted[#weighted + 1] = { tonumber(w) or 50, trim(mime) }
					end
				end
			end
			f:close()
		end
	end
	table.sort(weighted, function(a, b) return a[1] > b[1] end)

	local out = {}
	for _, pair in ipairs(weighted) do
		push_unique(out, pair[2])
	end
	for _, d in ipairs(dirs) do
		local f = io.open(d .. "/globs", "r")
		if f then
			for line in f:lines() do
				if line:sub(1, 1) ~= "#" then
					local mime, glob = line:match("^([^:]+):(.+)$")
					if mime and glob and glob:lower() == target then
						push_unique(out, trim(mime))
					end
				end
			end
			f:close()
		end
	end
	ext_mimes_cache[ext] = out
	return out
end

local function application_dirs()
	local home = os.getenv("HOME") or ""
	local data_home = os.getenv("XDG_DATA_HOME") or (home .. "/.local/share")
	local dirs = {}
	push_unique(dirs, data_home .. "/applications")
	for _, d in ipairs(split_dirs(os.getenv("XDG_DATA_DIRS") or "/usr/local/share:/usr/share")) do
		push_unique(dirs, d .. "/applications")
	end
	push_unique(dirs, "/usr/local/share/applications")
	push_unique(dirs, "/usr/share/applications")
	push_unique(dirs, "/var/lib/flatpak/exports/share/applications")
	push_unique(dirs, "/var/lib/snapd/desktop/applications")
	if home ~= "" then
		push_unique(dirs, home .. "/.local/share/flatpak/exports/share/applications")
	end
	return dirs
end

local function parse_desktop_name(text)
	local name_zh, name_zh2, name_en = nil, nil, nil
	local in_entry = false
	for raw in tostring(text or ""):gmatch("[^\r\n]+") do
		local line = trim(raw)
		if line:sub(1, 1) == "[" then
			in_entry = (line == "[Desktop Entry]")
		elseif in_entry and line ~= "" and line:sub(1, 1) ~= "#" then
			local k, v = line:match("^([^=]+)=(.*)$")
			if k then
				k, v = trim(k), trim(v)
				if k == "Name[zh_CN]" and not name_zh then name_zh = v
				elseif k == "Name[zh]" and not name_zh2 then name_zh2 = v
				elseif k == "Name" and not name_en then name_en = v end
			end
		end
	end
	return name_zh or name_zh2 or name_en
end

local function desktop_name_for_id(desktop_id)
	if not desktop_id or desktop_id:find("..", 1, true) or desktop_id:sub(1, 1) == "/" then
		return nil
	end
	local alt_id = desktop_id:gsub("%-", "/")
	for _, dir in ipairs(application_dirs()) do
		for _, p in ipairs({ dir .. "/" .. desktop_id, dir .. "/" .. alt_id }) do
			local f = io.open(p, "r")
			if f then
				local text = f:read("*a")
				f:close()
				local nm = parse_desktop_name(text)
				if nm and nm ~= "" then
					return nm
				end
			end
		end
	end
	return nil
end

local function add_mime_variant(cands, m)
	m = trim(m or "")
	if m == "" or m == "application/octet-stream" then
		return
	end
	if m:sub(1, 7) == "folder/" then m = "inode/directory" end
	push_unique(cands, m)
	local rest = m:match("^application/openxmlformats%-(.+)$")
	if rest then
		push_unique(cands, "application/vnd.openxmlformats-" .. rest)
	else
		local rest2 = m:match("^application/vnd%.openxmlformats%-(.+)$")
		if rest2 then
			push_unique(cands, "application/openxmlformats-" .. rest2)
		end
	end
end

local function system_default_for(run, mime, path)
	if command_basename(run) ~= "xdg-open" then
		return nil
	end
	local clean_path = tostring(path or ""):gsub("^local://", "")
	local fname = clean_path:match("([^/]+)$") or clean_path
	local ext = fname:match("%.([^.]+)$") or ""

	local cands = {}
	add_mime_variant(cands, mime)
	for _, m in ipairs(get_ext_mimes(ext)) do
		add_mime_variant(cands, m)
	end
	if #cands == 0 then
		return nil
	end

	local map = get_mimeapps_map()
	for _, cand in ipairs(cands) do
		local ids = map[cand]
		if ids then
			for i = 1, math.min(#ids, 3) do
				local nm = desktop_name_for_id(ids[i])
				if nm then
					local cat, icon = mime_category(cand)
					if cat == "打开" and clean_path ~= "" then
						local ec, ei = ext_category(clean_path)
						if ec ~= "打开" then
							cat, icon = ec, ei
						end
					end
					return cat, icon, nm
				end
			end
		end
	end
	return nil
end

local function clean_label(s, strip_prefix)
	local out = trim(s or "")
	if strip_prefix and strip_prefix ~= "" and out:sub(1, #strip_prefix) == strip_prefix then
		out = trim(out:sub(#strip_prefix + 1))
	end
	return out
end

local function compute_span_data(info, cfg)
	if not info then
		return nil
	end
	local kind = detect_kind(info.label, info.run)
	local sys_cat, sys_icon, sys_app = system_default_for(info.run, info.mime, info.path)
	local spans = {}

	local function add(text, fg, bg)
		spans[#spans + 1] = { text, fg, bg }
	end

	if cfg.prefix and cfg.prefix ~= "" then
		add(cfg.prefix, nil, nil)
	end

	if cfg.style == "chain" then
		local seg1_label, default_icon, second
		if sys_app then
			seg1_label, default_icon, second = sys_cat, sys_icon, sys_app
		else
			seg1_label, default_icon = chain_category(kind)
			second = command_basename(info.run)
		end
		local icon = cfg.icon ~= "" and cfg.icon or default_icon
		local text1 = icon ~= "" and (" " .. icon .. " " .. seg1_label .. " ") or (" " .. seg1_label .. " ")
		local c1 = cfg.bg ~= "" and cfg.bg or "#fe8019"
		local c2 = "#458588"
		add("\u{e0b6}", c1, nil)
		add(text1, "#1d2021", c1)
		add("\u{e0b0}", c1, c2)
		add(" " .. second .. " ", "#fbf1c7", c2)
		add("\u{e0b4}", c2, nil)
	else
		local bg_map = { editor = "#b8bb26", chrome = "#83a598", firefox = "#fe8019", browser = "#83a598", archive = "#fabd2f", media = "#d3869b" }
		local label = sys_app or clean_label(info.label, cfg.strip_prefix)
		local _, kind_icon = chain_category(kind)
		local icon = cfg.icon ~= "" and cfg.icon or (sys_icon or kind_icon)
		local bg = cfg.bg ~= "" and cfg.bg or bg_map[kind] or "#8ec07c"
		local fg = cfg.fg ~= "" and cfg.fg or "#1d2021"
		local text = icon ~= "" and (" " .. icon .. " " .. label .. " ") or (" " .. label .. " ")
		if cfg.style == "rounded" then
			add("\u{e0b6}", bg, nil)
			add(text, fg, bg)
			add("\u{e0b4}", bg, nil)
		elseif cfg.style == "right" then
			add(text, fg, bg)
			add("\u{e0b0}", bg, nil)
		else
			add("\u{e0b2}", bg, nil)
			add(text, fg, bg)
		end
	end

	if cfg.suffix and cfg.suffix ~= "" then
		add(cfg.suffix, nil, nil)
	end
	return spans
end

local function format_kb(kb)
	local bytes = kb * 1024
	local g = bytes / (1024 * 1024 * 1024)
	if g >= 1024 then
		return string.format(g >= 1024 * 10 and "%.0fT" or "%.1fT", g / 1024)
	elseif g >= 10 then
		return string.format("%.0fG", g)
	elseif g >= 1 then
		return string.format("%.1fG", g)
	end
	local m = bytes / (1024 * 1024)
	return string.format("%.0fM", m)
end

local disk_free_text = nil
local save_disk = ya.sync(function(_, text)
	disk_free_text = text
	ui.render()
end)

local function refresh_disk(cwd_str)
	if not cwd_str or cwd_str == "" or cwd_str:find("://", 1, true) then
		return
	end
	local out = Command("df")
		:arg({ "-k", "-P", "--", cwd_str })
		:stdout(Command.PIPED)
		:stderr(Command.NULL)
		:output()
	if out and out.status and out.status.success and out.stdout then
		for line in out.stdout:gmatch("[^\r\n]+") do
			local fs, blocks, used, avail = line:match("^(%S+)%s+(%d+)%s+(%d+)%s+(%d+)")
			if fs and tonumber(blocks) and tonumber(avail) then
				save_disk(format_kb(tonumber(avail)))
				return
			end
		end
	end
end

local function disk_spans_only(cfg, text, tail_bg)
	if not text then return nil end
	local bg = cfg.disk_bg ~= "" and cfg.disk_bg or "#b8bb26"
	local fg = cfg.disk_fg ~= "" and cfg.disk_fg or "#1d2021"
	local icon = cfg.disk_icon ~= "" and cfg.disk_icon or "\u{f0a0}"
	local label = icon ~= "" and (icon .. " " .. text) or text
	if cfg.style == "chain" then
		local out = {
			{ "\u{e0b6}", bg, nil },
			{ " " .. label .. " ", fg, bg },
		}
		if tail_bg then
			out[#out + 1] = { "\u{e0b0}", bg, tail_bg }
		else
			out[#out + 1] = { "\u{e0b4}", bg, nil }
		end
		return out
	end
	return {
		{ "\u{e0b6}", bg, nil },
		{ " " .. label .. " ", fg, bg },
		{ "\u{e0b4}", bg, nil },
	}
end

local function apply_position(fn, order, position)
	if position == "header_left" then
		Header:children_add(fn, order, Header.LEFT)
	elseif position == "status_right" then
		Status:children_add(fn, order, Status.RIGHT)
	elseif position == "status_left" then
		Status:children_add(fn, order, Status.LEFT)
	else
		Header:children_add(fn, order, Header.RIGHT)
	end
end

return {
	setup = function(self, args)
		args = args or {}
		local cfg = {
			position = args.position or "header_right",
			order = args.order or 2000,
			style = args.style or "chain",
			strip_prefix = args.strip_prefix ~= nil and args.strip_prefix or "使用 ",
			prefix = args.prefix or "",
			suffix = args.suffix or "",
			icon = args.icon or "",
			bg = args.bg or "",
			fg = args.fg or "",
			max_length = args.max_length or 16,
			disk = args.disk ~= nil and args.disk or true,
			disk_icon = args.disk_icon or "",
			disk_bg = args.disk_bg or "",
			disk_fg = args.disk_fg or "",
		}

		if cfg.disk then
			local last_disk_cwd = nil
			local request_disk = function()
				local ok, cwd = pcall(function() return cx.active.current.cwd end)
				if not ok or not cwd then return end
				local cwd_str = tostring(cwd):gsub("^local://", "")
				if cwd_str ~= last_disk_cwd then
					last_disk_cwd = cwd_str
					ya.emit("plugin", { self._id, "__disk__:" .. cwd_str })
				end
			end
			ps.sub("cd", request_disk)
			ps.sub("tab", request_disk)
			ps.sub("hover", request_disk)
		end

		local last_sig = false
		local last_opener = nil
		apply_position(function()
			local info = core_info_now()
			local sig = info and info.key or ""
			if sig ~= last_sig then
				last_sig = sig
				last_opener = compute_span_data(info, cfg)
			end

			local combined = {}
			if cfg.disk then
				local tail_bg = nil
				if last_opener and cfg.style == "chain" then
					tail_bg = last_opener[2] and last_opener[2][3]
				end
				local dsp = disk_spans_only(cfg, disk_free_text, tail_bg)
				if dsp then
					for _, s in ipairs(dsp) do combined[#combined + 1] = s end
				end
			end

			if last_opener then
				local start_i = 1
				if cfg.disk and #combined > 0 and cfg.style == "chain" and last_opener[1] and last_opener[1][1] == "\u{e0b6}" then
					start_i = 2
				elseif cfg.disk and #combined > 0 then
					combined[#combined + 1] = { " ", nil, nil }
				end
				for i = start_i, #last_opener do
					combined[#combined + 1] = last_opener[i]
				end
			end

			if #combined == 0 then
				return ""
			end
			local spans = {}
			for i, s in ipairs(combined) do
				local sp = ui.Span(s[1])
				if s[2] then sp = sp:fg(s[2]) end
				if s[3] then sp = sp:bg(s[3]) end
				spans[i] = sp
			end
			return ui.Line(spans)
		end, cfg.order, cfg.position)
	end,

	entry = function(_, job)
		local disk_cwd = job and job.args and tostring(job.args[1] or ""):match("^__disk__:(.*)$")
		if disk_cwd then
			return refresh_disk(disk_cwd)
		end
		local info = read_core()
		if not info then
			return ya.notify({ title = "默认打开方式", content = "当前没有可打开的文件", level = "warn", timeout = 3 })
		end
		ya.notify({
			title = "默认打开方式",
			content = info.label .. "\n" .. info.run,
			timeout = 6,
		})
	end,
}
