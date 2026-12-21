-- Split: exercises ui.mark_row, row_click -> ui.open_beside, and channel.rows
-- Join button -> voice.join through the real helper.
local M = {}

local MARK_ROW = '{"method":"ui.mark_row","payload":{"room":"discord:1:2","badges":[{"text":"SPLIT","tone":"accent"}],"tooltip":"Ctrl-click opens it beside","buttons":[{"id":"join","icon":"play","label":"Join"}]}}'

function M.ib_activate(_payload: string)
	ib_call(MARK_ROW)
end

function M.ib_deactivate() end
function M.ib_event(_payload: string) end
function M.ib_hook(_payload: string) end
function M.ib_decorate(_payload: string) end
function M.ib_command(_payload: string) end

function M.ib_input(payload: string)
	local input = ib_json_decode(payload)
	if type(input) ~= "table" then
		return
	end
	if input.kind == "row_click" and type(input.room) == "string" then
		ib_call('{"method":"ui.open_beside","payload":{"room":' .. ib_json_encode(input.room) .. "}}")
	elseif input.slot == "channel.rows" and type(input.subject) == "string" then
		ib_call('{"method":"voice.join","payload":{"room":' .. ib_json_encode(input.subject) .. "}}")
	end
end

return M
