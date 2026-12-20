-- /socket-echo <port>: connects to a local port over `net.socket`, sends
-- "hello\n", logs what comes back, and closes the connection.
local M = {}

local waiting: number? = nil

local function log_msg(level: string, message: string)
	yf_post(yf_json_encode({
		method = "log",
		payload = { level = level, message = message },
	}))
end

function M.yf_activate(_payload: string) end
function M.yf_deactivate() end

function M.yf_command(payload: string): string
	local cmd = yf_json_decode(payload)
	local port = 0
	if type(cmd) == "table" and type(cmd.options) == "table" and type(cmd.options.port) == "number" then
		port = cmd.options.port
	end
	local raw = yf_call(yf_json_encode({
		method = "net.connect",
		payload = { host = "127.0.0.1", port = port },
	}))
	local answer = yf_json_decode(raw)
	if type(answer) == "table" and type(answer.pending) == "table" and type(answer.pending.call) == "number" then
		waiting = answer.pending.call
		return yf_json_encode({ notice = { text = `Connecting to port {port}…` } })
	end
	return yf_json_encode({ notice = { text = `Not connecting: {raw}` } })
end

function M.yf_event(payload: string)
	if waiting == nil then
		return
	end
	local batch = yf_json_decode(payload)
	if type(batch) ~= "table" or type(batch.results) ~= "table" then
		return
	end
	for _, result in batch.results do
		if result.call == waiting then
			local ans = result.answer
			if type(ans) ~= "table" or type(ans.ok) ~= "table" then
				log_msg("error", `the connection didn't open: {yf_json_encode(ans)}`)
				waiting = nil
				return
			end
			local news = ans.ok
			local socket = news.socket
			if news.news == "connected" then
				yf_call(yf_json_encode({
					method = "net.send",
					payload = { socket = socket, text = "hello\n" },
				}))
			elseif news.news == "data" then
				log_msg("info", `it answered: {tostring(news.data_base64)}`)
				yf_call(yf_json_encode({
					method = "net.close",
					payload = { socket = socket },
				}))
			elseif news.news == "closed" then
				log_msg("info", `closed: {tostring(news.reason)}`)
				waiting = nil
			end
		end
	end
end

return M
