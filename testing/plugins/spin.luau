-- A plugin that never leaves `yf_activate`. The helper's watchdog cancels the
-- VM on deadline expiry, reporting FaultKind::Deadline while keeping the helper
-- running for other plugins.
local M = {}

function M.yf_activate(_payload: string)
	while true do
	end
end

function M.yf_deactivate() end
function M.yf_event(_payload: string) end
function M.yf_hook(_payload: string) end
function M.yf_command(_payload: string) end
function M.yf_decorate(_payload: string) end

return M
