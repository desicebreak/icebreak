-- A plugin that eats its own memory. `ib_activate` allocates strings in a loop
-- until the VM's hard byte limit refuses the allocation, producing
-- FaultKind::OutOfMemory and discarding the instance.
local M = {}

function M.ib_activate(_payload: string)
	local chunks = {}
	local block = string.rep("x", 65536)
	local i = 1
	while true do
		chunks[i] = block .. tostring(i)
		i += 1
	end
end

function M.ib_deactivate() end
function M.ib_event(_payload: string) end
function M.ib_hook(_payload: string) end
function M.ib_command(_payload: string) end
function M.ib_decorate(_payload: string) end

return M
