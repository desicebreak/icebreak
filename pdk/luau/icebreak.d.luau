-- Type definitions for Icebreak Luau plugins (API v1).
-- Point luau-lsp at this file for editor completion and static checking.

declare function yf_call(request_json: string): string
declare function yf_post(request_json: string): ()
declare function yf_json_decode(text: string): any
declare function yf_json_encode(value: any): string

export type ActivateAnswer = boolean | string | { error: string? } | nil

export type PluginModule = {
	yf_activate: ((context_json: string) -> ActivateAnswer)?,
	yf_deactivate: ((context_json: string) -> string?)?,
	yf_event: ((batch_json: string) -> ())?,
	yf_hook: ((hook_json: string) -> string?)?,
	yf_command: ((command_json: string) -> string?)?,
	yf_input: ((input_json: string) -> string?)?,
	yf_decorate: ((message_json: string) -> string?)?,
	yf_member_decorate: ((member_json: string) -> string?)?,
	yf_identity: ((identity_json: string) -> string?)?,
	yf_code_block: ((block_json: string) -> string?)?,
}
