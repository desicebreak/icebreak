-- Extras: opens Spotify and Steam links in their apps, keeps DMs first in the
-- quick switcher, puts startup timing in the window title, toasts relationship
-- changes, and replaces `timeline.intro` with a custom welcome.
local M = {}

local SPOTIFY_KINDS = {
	track = true,
	album = true,
	playlist = true,
	artist = true,
	episode = true,
	show = true,
}

local function app_link(url: string): (string?, string?)
	local path = string.match(url, "^([^?#]+)") or url
	local spotify = string.match(path, "^https://open%.spotify%.com/(.+)$")
	if spotify then
		local parts = {}
		for part in string.gmatch(spotify, "[^/]+") do
			table.insert(parts, part)
		end
		local idx = 1
		if parts[idx] and string.sub(parts[idx], 1, 5) == "intl-" then
			idx += 1
		end
		local kind = parts[idx]
		local id = parts[idx + 1]
		if kind and id and SPOTIFY_KINDS[kind] and string.match(id, "^[A-Za-z0-9]+$") then
			return "Open in Spotify", `spotify:{kind}:{id}`
		end
		return nil, nil
	end
	local steam_id = string.match(path, "^https://store%.steampowered%.com/app/(%d+)")
	if steam_id then
		return "Open in Steam", `steam://store/{steam_id}`
	end
	return nil, nil
end

function M.yf_activate(_payload: string) end
function M.yf_deactivate() end

function M.yf_hook(payload: string): string
	local req = yf_json_decode(payload)
	if type(req) ~= "table" or type(req.subject) ~= "table" then
		return '"unchanged"'
	end
	local subject = req.subject
	if type(subject.link) == "table" and type(subject.link.url) == "string" then
		local label, uri = app_link(subject.link.url)
		if label and uri then
			return yf_json_encode({
				changed = {
					link = {
						url = subject.link.url,
						offer = { label = label, uri = uri },
					},
				},
			})
		end
		return '"unchanged"'
	end
	if type(subject.switcher) == "table" and type(subject.switcher.places) == "table" then
		local ranked = {}
		for _, place in subject.switcher.places do
			if place.kind == "dm" then
				table.insert(ranked, place)
			end
		end
		for _, place in subject.switcher.places do
			if place.kind ~= "dm" then
				table.insert(ranked, place)
			end
		end
		return yf_json_encode({
			changed = {
				switcher = {
					query = subject.switcher.query,
					places = ranked,
				},
			},
		})
	end
	return '"unchanged"'
end

local function toast(text: string)
	yf_post(yf_json_encode({ method = "ui.toast", payload = { text = text } }))
end

function M.yf_event(payload: string)
	local batch = yf_json_decode(payload)
	if type(batch) ~= "table" or type(batch.events) ~= "table" then
		return
	end
	for _, env in batch.events do
		local kind = env.kind
		local body = if type(env.payload) == "table" then env.payload else {}
		local person = if type(body.person) == "string" then body.person else "someone"
		if kind == "startup_timing" and type(body.ready_ms) == "number" then
			local suffix = string.format("ready in %.1f s", body.ready_ms / 1000.0)
			yf_post(yf_json_encode({ method = "window.set_title", payload = { suffix = suffix } }))
		elseif kind == "relationship_add" then
			toast(`{person} is your friend now`)
		elseif kind == "relationship_remove" and body.was == "friend" then
			toast(`{person} is no longer your friend`)
		elseif kind == "relationship_request" and body.incoming == true then
			toast(`{person} sent you a friend request`)
		elseif kind == "room_selected" then
			local heading = if type(body.name) == "string" and #body.name > 0
				then `Welcome to #{body.name}`
				else "Welcome"
			yf_post(yf_json_encode({
				method = "ui.set_slot",
				payload = {
					slot = "timeline.intro",
					tree = {
						rows = {
							{ cells = { { kind = "heading", text = heading } } },
							{
								cells = {
									{
										kind = "image",
										src = "https://upload.wikimedia.org/wikipedia/commons/thumb/4/47/PNG_transparency_demonstration_1.png/330px-PNG_transparency_demonstration_1.png",
										text = "Dice, from Wikimedia Commons",
									},
								},
							},
							{
								cells = {
									{
										kind = "text",
										text = "This welcome is the Extras plugin's, in place of Icebreak's.",
									},
								},
							},
						},
					},
				},
			}))
		end
	end
end

return M
