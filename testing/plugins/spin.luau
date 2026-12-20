-- A plugin that never leaves `ib_activate`. The helper's watchdog cancels the
-- VM on deadline expiry, reporting FaultKind::Deadline while keeping the helper
-- running for other plugins.
local M = {}

function M.ib_activate(_payload: string)
	while true do
	end
end

function M.ib_deactivate() end
function M.ib_event(_payload: string) end
function M.ib_hook(_payload: string) end
function M.ib_command(_payload: string) end
function M.ib_decorate(_payload: string) end

return M
