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

    def public_key_auth_supported(self):
        return True

    def validate_public_key(self, username, key):
        return username == "fixture" and key == client_key.convert_to_public()

client_key = asyncssh.generate_private_key("ssh-rsa")

async def shell(process):
    # Synthetic PTY only. Never execute any input as a system command.
    if not process.term_type or process.command:
        process.exit(1)
        return
    process.stdout.write("READY\n")
    try:
        while True:
            try:
                line = await process.stdin.readline()
            except asyncssh.TerminalSizeChanged:
                continue
            if not line or line.strip() == "quit":
                break
            process.stdout.write("ECHO " + line.strip() + "\n")
    finally:
        process.exit(0)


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
        key_path = root.parent / "fixture-key"
        client_key.write_private_key(str(key_path), "pkcs1-pem")
        host_key = asyncssh.generate_private_key("ssh-rsa")
        restricted = await asyncssh.create_server(TestServer, "127.0.0.1", 0,
            server_host_keys=[host_key])
        server = await asyncssh.create_server(TestServer, "127.0.0.1", 0,
            server_host_keys=[host_key],
            process_factory=shell,
            sftp_factory=lambda ch: asyncssh.SFTPServer(ch, chroot=str(root)))
        # Isolate key exchange from user authentication: no client keys or
        # interactive prompts, and no fallback to classic DH on modern peers.
        password_servers = []
        for kex, key_type in (
                ("curve25519-sha256", "ssh-ed25519"),
                ("ecdh-sha2-nistp256", "ecdsa-sha2-nistp256"),
                ("diffie-hellman-group14-sha256", "ssh-rsa"),
                ("mlkem768x25519-sha256", "ssh-ed25519")):
            try:
                peer = await asyncssh.create_server(
                    TestServer, "127.0.0.1", 0, kex_algs=[kex],
                    server_host_keys=[asyncssh.generate_private_key(key_type)],
                    public_key_auth=False, kbdint_auth=False, password_auth=True,
                    process_factory=shell,
                    sftp_factory=lambda ch: asyncssh.SFTPServer(ch, chroot=str(root)))
            except ValueError:
                if kex != "mlkem768x25519-sha256":
                    raise
                print("Test server lacks ML-KEM support")
                continue
            password_servers.append((kex, peer))
        ports = ",".join(f"{kex}:{peer.get_port()}" for kex, peer in password_servers)
        env = dict(os.environ, TEST_SSH_PASSWORD_PORTS=ports,
                   TEST_SSH_RESTRICTED_PORT=str(restricted.get_port()),
                   TEST_SSH_KEY=str(key_path), TEST_SSH_PORT=str(server.get_port()), TEST_FTP_PORT=str(ftp(root, False)),
                   TEST_FTPS_PORT=str(ftp(root, True)), TEST_TRANSFER_PASSWORD=secret,
                   TEST_TRANSFER_CA=str(root.parent / "root.der"))
        result = await asyncio.to_thread(subprocess.run,
            ["cargo", "test", "--locked", "-p", "rustdown-app", "--bin", "NotepadDot",
             "loopback_", "--", "--ignored"], env=env, timeout=360)
        servers = [server, restricted] + [peer for _, peer in password_servers]
        for peer in servers:
            peer.close()
        await asyncio.gather(*(peer.wait_closed() for peer in servers))
        return result.returncode

if __name__ == "__main__":
    raise SystemExit(asyncio.run(run()))
