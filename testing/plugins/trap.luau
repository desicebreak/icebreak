-- A plugin that raises an unhandled runtime error in `ib_activate`. The runtime
-- reports FaultKind::Trap, discards the instance, and keeps serving others.
local M = {}

function M.ib_activate(_payload: string)
	error("unreachable")
end

function M.ib_deactivate() end
function M.ib_event(_payload: string) end
function M.ib_hook(_payload: string) end
function M.ib_command(_payload: string) end
function M.ib_decorate(_payload: string) end

return M
