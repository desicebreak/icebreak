-- A hook that reads one of its settings (`signature`) synchronously through
-- `yf_call` and answers with it as the draft's body. If the host returned
-- `pending` instead of `{"ok":<value>}`, the answer fails decoding as JSON.
local M = {}

function M.yf_activate(_payload: string) end
function M.yf_deactivate() end
function M.yf_event(_payload: string) end

function M.yf_hook(_payload: string): string
	local answer = yf_call('{"method":"settings.get","payload":{"key":"signature"}}')
	local parsed = yf_json_decode(answer)
	if parsed == nil or parsed.ok == nil then
		return "not-json-because-pending"
	end
	return '{"changed":{"draft":{"room":"room-1","body":'
		.. yf_json_encode(parsed.ok)
		.. ',"attachments":[]}}}'
end

function M.yf_command(_payload: string) end
function M.yf_decorate(_payload: string) end

return M
