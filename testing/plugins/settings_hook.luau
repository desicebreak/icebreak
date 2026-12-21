-- A hook that reads one of its settings (`signature`) synchronously through
-- `ib_call` and answers with it as the draft's body. If the host returned
-- `pending` instead of `{"ok":<value>}`, the answer fails decoding as JSON.
local M = {}

function M.ib_activate(_payload: string) end
function M.ib_deactivate() end
function M.ib_event(_payload: string) end

function M.ib_hook(_payload: string): string
	local answer = ib_call('{"method":"settings.get","payload":{"key":"signature"}}')
	local parsed = ib_json_decode(answer)
	if parsed == nil or parsed.ok == nil then
		return "not-json-because-pending"
	end
	return '{"changed":{"draft":{"room":"room-1","body":'
		.. ib_json_encode(parsed.ok)
		.. ',"attachments":[]}}}'
end

function M.ib_command(_payload: string) end
function M.ib_decorate(_payload: string) end

return M
