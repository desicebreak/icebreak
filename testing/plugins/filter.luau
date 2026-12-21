-- A filter: the plugin an outgoing message stops at, and the one a chain
-- rewrites the text in. `ib_hook` answers with a fixed draft of its own, which
-- the chain carries forward and the send then goes out with.
local M = {}

function M.ib_activate(_payload: string) end
function M.ib_deactivate() end
function M.ib_event(_payload: string) end

function M.ib_hook(_payload: string): string
	return '{"changed":{"draft":{"room":"filtered-room","body":"filtered","attachments":[]}}}'
end

function M.ib_command(_payload: string) end
function M.ib_decorate(_payload: string) end

return M
