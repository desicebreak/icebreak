-- A plugin whose input handler starts a share, for the path where Icebreak's
-- answer is late. `yf_input` calls `yf_call` with `voice.go_live`, which waits
-- on the parent, and then does a short loop of its own work once the wait ends.
-- The test checks the instance is never faulted for the host's lateness.
local M = {}

function M.yf_activate(_payload: string) end
function M.yf_deactivate() end
function M.yf_event(_payload: string) end

function M.yf_input(_payload: string)
	yf_call('{"method":"voice.go_live","payload":{"resolution":"1080","fps":120}}')
	local acc = 0
	for i = 1, 200000 do
		acc += i
	end
end

function M.yf_hook(_payload: string) end
function M.yf_command(_payload: string) end
function M.yf_decorate(_payload: string) end

return M
