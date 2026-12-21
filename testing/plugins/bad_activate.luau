-- A plugin that refuses to start by returning false from `ib_activate`, which
-- the runtime reports as FaultKind::ActivateFailed. The end-to-end test expects
-- that fault and a helper that is still running.
local M = {}

function M.ib_activate(_payload: string)
	return false
end

function M.ib_deactivate() end
function M.ib_event(_payload: string) end
function M.ib_hook(_payload: string) end
function M.ib_command(_payload: string) end
function M.ib_decorate(_payload: string) end

return M
