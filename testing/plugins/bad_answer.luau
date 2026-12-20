-- A plugin that answers nonsense where the ABI says a HookOutcome goes: it
-- returns its own question, and a HookRequest is not a HookOutcome. The helper
-- counts that as a FaultKind::BadAnswer and fails open, so the message goes out
-- as it was and the rest of the chain still runs.
local M = {}

function M.yf_activate(_payload: string) end
function M.yf_deactivate() end
function M.yf_event(_payload: string) end

function M.yf_hook(payload: string): string
	return payload
end

function M.yf_command(_payload: string) end
function M.yf_decorate(_payload: string) end

return M
