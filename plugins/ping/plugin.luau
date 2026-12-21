-- /ping: the smallest Icebreak plugin that does something.
--
-- Adds one command (`/ping`) that reads the plugin's `reply` setting (default
-- "pong") and returns it as a notice in the room where it was typed. Also
-- declares a context-menu row in its manifest (`ib_input` ignores clicks).
local M = {}

function M.ib_activate(_payload: string) end
function M.ib_deactivate() end
function M.ib_event(_payload: string) end
function M.ib_hook(_payload: string): string
	return '"unchanged"'
end
function M.ib_input(_payload: string) end

function M.ib_command(_payload: string): string
	local raw = ib_call('{"method":"settings.get","payload":{"key":"reply"}}')
	local parsed = ib_json_decode(raw)
	local reply = "pong"
	if type(parsed) == "table" and type(parsed.ok) == "string" then
		local trimmed = string.match(parsed.ok, "^%s*(.-)%s*$")
		if trimmed ~= nil and #trimmed > 0 then
			reply = parsed.ok
		end
	end
	return ib_json_encode({ notice = { text = reply } })
end

return M
