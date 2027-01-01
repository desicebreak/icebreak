"""A git host over HTTPS for one repository on this machine, with a certificate
of an authority made for the run: what a plugin's address names, where the
emulator reaches no real one (testing/android_plugins.py).
"""
import contextlib
import http.server
import os
import ssl
import subprocess
import threading

ADDRESS = '127.0.0.1'


def git_answer(repositories, request, body):
    """What `git http-backend` answers `request`: its status, headers and data."""
    path, _, query = request.path.partition('?')
    header = request.headers.get
    done = subprocess.run(
        ['git', 'http-backend'], input=body, capture_output=True, check=True,
        env=dict(os.environ, GIT_PROJECT_ROOT=str(repositories), GIT_HTTP_EXPORT_ALL='1',
                 REQUEST_METHOD=request.command, PATH_INFO=path, QUERY_STRING=query,
                 CONTENT_TYPE=header('content-type', ''), CONTENT_LENGTH=str(len(body)),
                 HTTP_CONTENT_ENCODING=header('content-encoding', ''),
                 GIT_PROTOCOL=header('git-protocol', '')))
    head, _, data = done.stdout.partition(b'\r\n\r\n')
    headers = [line.split(': ', 1) for line in head.decode().splitlines()]
    status = next((int(value[:3]) for name, value in headers if name == 'Status'), 200)
    return status, [header for header in headers if header[0] != 'Status'], data


def certificates(folder):
    """An authority and this address's certificate from it: (the authority's,
    the address's, its key), as PEM files in `folder`."""
    authority, authority_key = folder / 'authority.pem', folder / 'authority.key'
    key, request, certificate = (folder / f'host.{kind}' for kind in ('key', 'csr', 'pem'))
    extensions = folder / 'host.ext'
    extensions.write_text(f'subjectAltName=IP:{ADDRESS}\nbasicConstraints=CA:FALSE\n')

    def openssl(*arguments):
        subprocess.run(['openssl', *map(str, arguments)], check=True, capture_output=True)

    openssl('req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-days', 2, '-subj', '/CN=Icebreak tests',
            '-keyout', authority_key, '-out', authority)
    openssl('req', '-newkey', 'rsa:2048', '-nodes', '-subj', f'/CN={ADDRESS}', '-keyout', key, '-out', request)
    openssl('x509', '-req', '-days', 2, '-in', request, '-CA', authority, '-CAkey', authority_key,
            '-CAcreateserial', '-extfile', extensions, '-out', certificate)
    return authority, certificate, key


@contextlib.contextmanager
def serve(repositories, folder):
    """Serves the bare repositories under `repositories`; yields the port and
    the authority to trust."""
    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            body = self.rfile.read(int(self.headers.get('content-length') or 0))
            status, headers, data = git_answer(repositories, self, body)
            self.send_response(status)
            for name, value in headers:
                self.send_header(name, value)
            self.send_header('Content-Length', str(len(data)))
            self.end_headers()
            self.wfile.write(data)

        do_POST = do_GET

        def log_message(self, *_):
            pass

    authority, certificate, key = certificates(folder)
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(certificate, key)
    with http.server.ThreadingHTTPServer((ADDRESS, 0), Handler) as server:
        server.socket = context.wrap_socket(server.socket, server_side=True)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            yield server.server_port, authority
        finally:
            server.shutdown()
