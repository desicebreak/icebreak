-- Controls: a SpotifyControls-style sample exercising voice.panel, keybinds,
-- composer attachment, replacement sound, activity, and Spotify host calls.
local M = {}

local playing = true

local PANEL_PAUSE = '{"method":"ui.set_slot","payload":{"slot":"voice.panel","tree":{"rows":[{"cells":[{"kind":"button","id":"back","icon":"previous","text":"Back","tooltip":"Previous song"},{"kind":"button","id":"toggle","icon":"pause","text":"Pause","tooltip":"Pause"},{"kind":"button","id":"next","icon":"next","text":"Next","tooltip":"Next song"}]}]}}}'
local PANEL_PLAY = '{"method":"ui.set_slot","payload":{"slot":"voice.panel","tree":{"rows":[{"cells":[{"kind":"button","id":"back","icon":"previous","text":"Back","tooltip":"Previous song"},{"kind":"button","id":"toggle","icon":"play","text":"Play","tooltip":"Play"},{"kind":"button","id":"next","icon":"next","text":"Next","tooltip":"Next song"}]}]}}}'
local COMPOSER = '{"method":"ui.set_slot","payload":{"slot":"composer","tree":{"rows":[{"cells":[{"kind":"button","id":"share","text":"Share logo"}]}]}}}'
local ACTIVITY_SET = '{"method":"activity.set","payload":{"kind":"listening","name":"Controls sample","details":"Skipping songs from Icebreak","buttons":[{"label":"Icebreak","url":"https://github.com/desicebreak/icebreak"}]}}'

local function update_panel()
	ib_call(if playing then PANEL_PAUSE else PANEL_PLAY)
end

function M.ib_activate(_payload: string)
	update_panel()
	ib_call(COMPOSER)
end

function M.ib_deactivate() end

function M.ib_event(payload: string)
	if string.find(payload, '"playing":true', 1, true) then
		playing = true
		update_panel()
	elseif string.find(payload, '"playing":false', 1, true) then
		playing = false
		update_panel()
	end
end

function M.ib_hook(_payload: string) end
function M.ib_decorate(_payload: string) end

function M.ib_input(payload: string)
	local input = ib_json_decode(payload)
	if type(input) ~= "table" then
		return
	end
	local action = input.id or input.action
	if action == "back" then
		ib_call('{"method":"spotify.previous"}')
	elseif action == "next" then
		ib_call('{"method":"spotify.next"}')
	elseif action == "toggle" then
		if playing then
			ib_call('{"method":"spotify.pause"}')
			playing = false
		else
			ib_call('{"method":"spotify.play"}')
			playing = true
		end
		update_panel()
	elseif action == "share" and type(input.subject) == "string" then
		ib_call(
			'{"method":"messages.attach","payload":{"room":'
				.. ib_json_encode(input.subject)
				.. ',"body":"Sent with the Controls sample","attachments":[{"name":"logo.png","asset":"logo"}]}}'
		)
	end
end

function M.ib_command(payload: string): string?
	local cmd = ib_json_decode(payload)
	local name = if type(cmd) == "table" then cmd.name else nil
	if name == "controls-activity" then
		return '{"value":' .. ib_call(ACTIVITY_SET) .. "}"
	elseif name == "controls-clear" then
		return '{"value":' .. ib_call('{"method":"activity.clear"}') .. "}"
	elseif name == "controls-now" then
		return '{"value":' .. ib_call('{"method":"spotify.now"}') .. "}"
	end
	return nil
end

return M
