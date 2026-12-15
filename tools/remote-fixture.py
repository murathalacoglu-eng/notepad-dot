"""One-shot loopback servers for the Windows transport integration test."""
import asyncio
import os
import pathlib
import secrets
import subprocess
import tempfile
import threading

import asyncssh
from pyftpdlib.authorizers import DummyAuthorizer
from pyftpdlib.handlers import FTPHandler, TLS_FTPHandler
from pyftpdlib.servers import FTPServer
from pyftpdlib.ioloop import IOLoop
from cryptography import x509
from cryptography.hazmat.primitives.asymmetric import rsa
from cryptography.hazmat.primitives import hashes, serialization
import datetime

class TestServer(asyncssh.SSHServer):
    def begin_auth(self, username):
        return True

    def password_auth_supported(self):
        return True

    def validate_password(self, username, password):
        return username == "fixture" and password == secret

secret = secrets.token_hex(24)

def ftp(root, tls):
    class Handler(TLS_FTPHandler if tls else FTPHandler):
        pass
    if tls:
        key = rsa.generate_private_key(public_exponent=65537, key_size=2048)
        name = x509.Name([x509.NameAttribute(x509.NameOID.COMMON_NAME, "localhost")])
        now = datetime.datetime.now(datetime.timezone.utc)
        ca_key = rsa.generate_private_key(public_exponent=65537, key_size=2048)
        issuer = x509.Name([x509.NameAttribute(x509.NameOID.COMMON_NAME, "Loopback fixture CA")])
        ca = (x509.CertificateBuilder().subject_name(issuer).issuer_name(issuer)
              .public_key(ca_key.public_key()).serial_number(12).not_valid_before(now)
              .add_extension(x509.BasicConstraints(ca=True, path_length=0), critical=True)
              .not_valid_after(now + datetime.timedelta(hours=1)).sign(ca_key, hashes.SHA256()))
        (root.parent / "root.der").write_bytes(ca.public_bytes(serialization.Encoding.DER))
        cert = (x509.CertificateBuilder().subject_name(name).issuer_name(issuer)
                .public_key(key.public_key()).serial_number(13).not_valid_before(now)
                .add_extension(x509.SubjectAlternativeName([x509.DNSName("localhost")]), critical=False)
                .not_valid_after(now + datetime.timedelta(hours=1)).sign(ca_key, hashes.SHA256()))
        pem = pathlib.Path(root).parent / "local.pem"
        pem.write_bytes(key.private_bytes(serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8,
                                          serialization.NoEncryption()) + cert.public_bytes(serialization.Encoding.PEM))
        Handler.certfile = str(pem)
        Handler.tls_control_required = Handler.tls_data_required = True
    if not tls:
        Handler.encoding = "cp1254"
    Handler.authorizer = DummyAuthorizer()
    Handler.authorizer.add_user("fixture", secret, str(root), perm="elradfmwMT")
    server = FTPServer(("127.0.0.1", 0), Handler, ioloop=IOLoop())
    port = server.socket.getsockname()[1]
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return port

async def run():
    with tempfile.TemporaryDirectory() as folder:
        root = pathlib.Path(folder) / "data"
        root.mkdir()
        server = await asyncssh.create_server(TestServer, "127.0.0.1", 0,
            server_host_keys=[asyncssh.generate_private_key("ssh-rsa")],
            sftp_factory=lambda ch: asyncssh.SFTPServer(ch, chroot=str(root)))
        env = dict(os.environ, TEST_SSH_PORT=str(server.get_port()), TEST_FTP_PORT=str(ftp(root, False)),
                   TEST_FTPS_PORT=str(ftp(root, True)), TEST_TRANSFER_PASSWORD=secret,
                   TEST_TRANSFER_CA=str(root.parent / "root.der"))
        result = await asyncio.to_thread(subprocess.run,
            ["cargo", "test", "--locked", "-p", "rustdown-app", "--bin", "NotepadDot",
             "remote::tests::loopback_transfers", "--", "--ignored", "--exact"], env=env, timeout=360)
        server.close()
        await server.wait_closed()
        return result.returncode

if __name__ == "__main__":
    raise SystemExit(asyncio.run(run()))
