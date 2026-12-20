-- A plugin that prints text during `yf_event`. Because the helper's stdout is
-- the framed JSON pipe to Icebreak, `print` must be intercepted and routed to
-- the plugin log stream so the next frame still reads cleanly.
local M = {}

function M.yf_activate(_payload: string) end
function M.yf_deactivate() end

function M.yf_event(_payload: string)
	print("hello")
end

function M.yf_hook(_payload: string) end
function M.yf_command(_payload: string) end
function M.yf_decorate(_payload: string) end

return M
