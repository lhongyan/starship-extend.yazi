--- @since 26.9.1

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

local get_job_state = ya.sync(function(st)
	return { seq = st.seq or 0, cfg = st.cfg }
end)

local function compute_segment(info, cfg)
	if not info then
		return ""
	end
	local label = info.label
	if cfg.strip_prefix and cfg.strip_prefix ~= "" and label:sub(1, #cfg.strip_prefix) == cfg.strip_prefix then
		label = label:sub(#cfg.strip_prefix + 1)
	end
	label = truncate_utf8(label, cfg.max_length)
	label = (cfg.prefix or "") .. label .. (cfg.suffix or "")

	local cmd = Command(cfg.bin)
		:arg("render")
		:arg("--label"):arg(label)
		:arg("--run"):arg(info.run)
		:arg("--style"):arg(cfg.style)
		:arg("--strip"):arg("")
	if cfg.icon and cfg.icon ~= "" then
		cmd:arg("--icon"):arg(cfg.icon)
	end
	if cfg.bg and cfg.bg ~= "" then
		cmd:arg("--bg"):arg(cfg.bg)
	end
	if cfg.fg and cfg.fg ~= "" then
		cmd:arg("--fg"):arg(cfg.fg)
	end
	if info.mime and info.mime ~= "" then
		cmd:arg("--mime"):arg(info.mime)
	end
	if info.path and info.path ~= "" then
		cmd:arg("--path"):arg(info.path)
	end

	local out = cmd:stdin(Command.NULL):stdout(Command.PIPED):stderr(Command.NULL):output()
	if out and out.status.success then
		return (out.stdout or ""):gsub("[\r\n]+$", "")
	end
	return ""
end

local save = ya.sync(function(st, payload)
	if payload.seq >= (st.seq or 0) then
		st.output = payload.ansi
		st.rendered_sig = payload.sig
	end
	if payload.sig == st.inflight_sig then
		st.inflight_sig = nil
	end
	local render = ui.render or ya.render
	render()
end)

local function async_worker(seq)
	local st = get_job_state()
	local info = read_core()
	local ansi = compute_segment(info, st.cfg)
	save({ sig = info and info.key or "", seq = seq, ansi = ansi })
end

local function file_readable(p)
	local f = io.open(p, "rb")
	if f then
		f:close()
		return true
	end
	return false
end

local function ensure_binary(custom_bin)
	if custom_bin and custom_bin ~= "" and custom_bin ~= "opener" then
		return custom_bin
	end
	local home = os.getenv("HOME") or ""
	local local_bin = home .. "/.local/bin/opener"
	if file_readable(local_bin) then
		return local_bin
	end

	local data_home = os.getenv("XDG_DATA_HOME") or (home .. "/.local/share")
	local dir = data_home .. "/starship-extend.yazi"
	local dest = dir .. "/opener"
	local cfg_dir = (os.getenv("XDG_CONFIG_HOME") or (home .. "/.config"))
	pcall(function()
		if rt and rt.path and rt.path.config_dir then
			cfg_dir = tostring(rt.path.config_dir)
		end
	end)
	local asset = cfg_dir .. "/plugins/starship-extend.yazi/assets/opener"

	local asset_size = 0
	if file_readable(asset) then
		local fa = io.open(asset, "rb")
		if fa then
			asset_size = fa:seek("end") or 0
			fa:close()
		end
	end
	local dest_size = 0
	if file_readable(dest) then
		local fd = io.open(dest, "rb")
		if fd then
			dest_size = fd:seek("end") or 0
			fd:close()
		end
	end
	if asset_size > 0 and (asset_size ~= dest_size or dest_size == 0) then
		os.execute(string.format('mkdir -p "%s"', dir))
		local tmp = dest .. ".tmp"
		local fin, fout = io.open(asset, "rb"), io.open(tmp, "wb")
		local copied = false
		if fin and fout then
			local data = fin:read("*a")
			if data and #data == asset_size then
				copied = fout:write(data) ~= nil
			end
		end
		if fin then fin:close() end
		if fout then fout:close() end
		if copied then
			os.execute(string.format('mv -f "%s" "%s" && chmod 755 "%s"', tmp, dest, dest))
		end
	end
	if file_readable(dest) and dest_size >= 0 then
		local fd = io.open(dest, "rb")
		if fd then
			local sz = fd:seek("end") or 0
			fd:close()
			if sz > 0 and (asset_size == 0 or sz == asset_size) then
				return dest
			end
		end
	end
	return custom_bin or "opener"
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
	setup = function(st, args)
		args = args or {}
		st.cfg = {
			bin = ensure_binary(args.bin),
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
		}
		st.output = ""
		st.rendered_sig = false
		st.inflight_sig = nil
		st.seq = 0

		local function request_if_stale()
			local sig = sig_of_hover()
			if sig == st.rendered_sig or sig == st.inflight_sig then
				return
			end
			st.inflight_sig = sig
			st.seq = (st.seq or 0) + 1
			ya.async(async_worker, st.seq)
		end

		apply_position(function()
			request_if_stale()
			if not st.output or st.output == "" then
				return ui.Span("")
			end
			local ok, line = pcall(ui.Line.parse, st.output)
			if ok and line then
				return line
			end
			return ui.Span(st.output)
		end, st.cfg.order, st.cfg.position)

		pcall(ps.sub, "hover", request_if_stale)
		pcall(ps.sub, "cd", request_if_stale)
		pcall(ps.sub, "tab", request_if_stale)
		pcall(ps.sub, "load", request_if_stale)
	end,

	entry = function()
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
