-- A plugin that refuses to start by returning false from `yf_activate`, which
-- the runtime reports as FaultKind::ActivateFailed. The end-to-end test expects
-- that fault and a helper that is still running.
local M = {}

function M.yf_activate(_payload: string)
	return false
end

function M.yf_deactivate() end
function M.yf_event(_payload: string) end
function M.yf_hook(_payload: string) end
function M.yf_command(_payload: string) end
function M.yf_decorate(_payload: string) end

return M
