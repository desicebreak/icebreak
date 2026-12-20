--!strict

local M = {}

function M.yf_activate(_raw: string)
	return nil
end

function M.yf_command(raw: string): string
	local req = yf_json_decode(raw)
	local name = "world"
	if type(req) == "table" and type(req.options) == "table" and type(req.options.name) == "string" and req.options.name ~= "" then
		name = req.options.name
	end
	return yf_json_encode({ text = "Hello, " .. name .. "!" })
end

return M
