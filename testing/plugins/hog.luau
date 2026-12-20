-- A plugin that eats its own memory. `yf_activate` allocates strings in a loop
-- until the VM's hard byte limit refuses the allocation, producing
-- FaultKind::OutOfMemory and discarding the instance.
local M = {}

function M.yf_activate(_payload: string)
	local chunks = {}
	local block = string.rep("x", 65536)
	local i = 1
	while true do
		chunks[i] = block .. tostring(i)
		i += 1
	end
end

function M.yf_deactivate() end
function M.yf_event(_payload: string) end
function M.yf_hook(_payload: string) end
function M.yf_command(_payload: string) end
function M.yf_decorate(_payload: string) end

return M
