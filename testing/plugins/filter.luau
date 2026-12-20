-- A filter: the plugin an outgoing message stops at, and the one a chain
-- rewrites the text in. `yf_hook` answers with a fixed draft of its own, which
-- the chain carries forward and the send then goes out with.
local M = {}

function M.yf_activate(_payload: string) end
function M.yf_deactivate() end
function M.yf_event(_payload: string) end

function M.yf_hook(_payload: string): string
	return '{"changed":{"draft":{"room":"filtered-room","body":"filtered","attachments":[]}}}'
end

function M.yf_command(_payload: string) end
function M.yf_decorate(_payload: string) end

return M
