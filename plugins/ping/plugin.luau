-- /ping: the smallest Icebreak plugin that does something.
--
-- Adds one command (`/ping`) that reads the plugin's `reply` setting (default
-- "pong") and returns it as a notice in the room where it was typed. Also
-- declares a context-menu row in its manifest (`yf_input` ignores clicks).
local M = {}

function M.yf_activate(_payload: string) end
function M.yf_deactivate() end
function M.yf_event(_payload: string) end
function M.yf_hook(_payload: string): string
	return '"unchanged"'
end
function M.yf_input(_payload: string) end

function M.yf_command(_payload: string): string
	local raw = yf_call('{"method":"settings.get","payload":{"key":"reply"}}')
	local parsed = yf_json_decode(raw)
	local reply = "pong"
	if type(parsed) == "table" and type(parsed.ok) == "string" then
		local trimmed = string.match(parsed.ok, "^%s*(.-)%s*$")
		if trimmed ~= nil and #trimmed > 0 then
			reply = parsed.ok
		end
	end
	return yf_json_encode({ notice = { text = reply } })
end

return M
