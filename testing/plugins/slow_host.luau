-- A plugin whose event handler asks Icebreak for an `http.fetch`, which the
-- parent's network gate answers asynchronously via a later event.
local M = {}

function M.yf_activate(_payload: string) end
function M.yf_deactivate() end

function M.yf_event(_payload: string)
	yf_call('{"method":"http.fetch","payload":{"method":"GET","url":"https://api.example.com/version"}}')
end

function M.yf_hook(_payload: string) end
function M.yf_command(_payload: string) end
function M.yf_decorate(_payload: string) end

return M
