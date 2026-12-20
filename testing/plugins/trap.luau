-- A plugin that raises an unhandled runtime error in `yf_activate`. The runtime
-- reports FaultKind::Trap, discards the instance, and keeps serving others.
local M = {}

function M.yf_activate(_payload: string)
	error("unreachable")
end

function M.yf_deactivate() end
function M.yf_event(_payload: string) end
function M.yf_hook(_payload: string) end
function M.yf_command(_payload: string) end
function M.yf_decorate(_payload: string) end

return M
