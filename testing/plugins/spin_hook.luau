-- A plugin that activates and then spins forever in `ib_hook`. The helper's
-- watchdog cancels it when its hook deadline expires, producing a Deadline
-- fault and letting the hook chain fail open.
local M = {}

function M.ib_activate(_payload: string) end
function M.ib_deactivate() end
function M.ib_event(_payload: string) end

function M.ib_hook(_payload: string)
	while true do
	end
end

function M.ib_command(_payload: string) end
function M.ib_decorate(_payload: string) end

return M
