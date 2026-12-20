-- A plugin that activates and then spins forever in `yf_hook`. The helper's
-- watchdog cancels it when its hook deadline expires, producing a Deadline
-- fault and letting the hook chain fail open.
local M = {}

function M.yf_activate(_payload: string) end
function M.yf_deactivate() end
function M.yf_event(_payload: string) end

function M.yf_hook(_payload: string)
	while true do
	end
end

function M.yf_command(_payload: string) end
function M.yf_decorate(_payload: string) end

return M
