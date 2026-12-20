-- Controls: a SpotifyControls-style sample exercising voice.panel, keybinds,
-- composer attachment, replacement sound, activity, and Spotify host calls.
local M = {}

local playing = true

local PANEL_PAUSE = '{"method":"ui.set_slot","payload":{"slot":"voice.panel","tree":{"rows":[{"cells":[{"kind":"button","id":"back","icon":"previous","text":"Back","tooltip":"Previous song"},{"kind":"button","id":"toggle","icon":"pause","text":"Pause","tooltip":"Pause"},{"kind":"button","id":"next","icon":"next","text":"Next","tooltip":"Next song"}]}]}}}'
local PANEL_PLAY = '{"method":"ui.set_slot","payload":{"slot":"voice.panel","tree":{"rows":[{"cells":[{"kind":"button","id":"back","icon":"previous","text":"Back","tooltip":"Previous song"},{"kind":"button","id":"toggle","icon":"play","text":"Play","tooltip":"Play"},{"kind":"button","id":"next","icon":"next","text":"Next","tooltip":"Next song"}]}]}}}'
local COMPOSER = '{"method":"ui.set_slot","payload":{"slot":"composer","tree":{"rows":[{"cells":[{"kind":"button","id":"share","text":"Share logo"}]}]}}}'
local ACTIVITY_SET = '{"method":"activity.set","payload":{"kind":"listening","name":"Controls sample","details":"Skipping songs from Icebreak","buttons":[{"label":"Icebreak","url":"https://github.com/desicebreak/icebreak"}]}}'

local function update_panel()
	yf_call(if playing then PANEL_PAUSE else PANEL_PLAY)
end

function M.yf_activate(_payload: string)
	update_panel()
	yf_call(COMPOSER)
end

function M.yf_deactivate() end

function M.yf_event(payload: string)
	if string.find(payload, '"playing":true', 1, true) then
		playing = true
		update_panel()
	elseif string.find(payload, '"playing":false', 1, true) then
		playing = false
		update_panel()
	end
end

function M.yf_hook(_payload: string) end
function M.yf_decorate(_payload: string) end

function M.yf_input(payload: string)
	local input = yf_json_decode(payload)
	if type(input) ~= "table" then
		return
	end
	local action = input.id or input.action
	if action == "back" then
		yf_call('{"method":"spotify.previous"}')
	elseif action == "next" then
		yf_call('{"method":"spotify.next"}')
	elseif action == "toggle" then
		if playing then
			yf_call('{"method":"spotify.pause"}')
			playing = false
		else
			yf_call('{"method":"spotify.play"}')
			playing = true
		end
		update_panel()
	elseif action == "share" and type(input.subject) == "string" then
		yf_call(
			'{"method":"messages.attach","payload":{"room":'
				.. yf_json_encode(input.subject)
				.. ',"body":"Sent with the Controls sample","attachments":[{"name":"logo.png","asset":"logo"}]}}'
		)
	end
end

function M.yf_command(payload: string): string?
	local cmd = yf_json_decode(payload)
	local name = if type(cmd) == "table" then cmd.name else nil
	if name == "controls-activity" then
		return '{"value":' .. yf_call(ACTIVITY_SET) .. "}"
	elseif name == "controls-clear" then
		return '{"value":' .. yf_call('{"method":"activity.clear"}') .. "}"
	elseif name == "controls-now" then
		return '{"value":' .. yf_call('{"method":"spotify.now"}') .. "}"
	end
	return nil
end

return M
