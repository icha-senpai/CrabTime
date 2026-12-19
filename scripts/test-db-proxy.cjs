// Loopback-only TCP relay. Stopping it drops established WebSockets but leaves
// the disposable SpaceTimeDB process, data, and signing keys alone.
const net = require('node:net');

const [listen = '3001', upstream = '3000', ...extra] = process.argv.slice(2);
const port = Number(listen);
const upstreamPort = Number(upstream);
const validPort = (value) => Number.isInteger(value) && value >= 1024 && value <= 65535;

if (!validPort(port) || !validPort(upstreamPort) || port === upstreamPort || extra.length) {
    console.error('Usage: node scripts/test-db-proxy.cjs [listen-port] [test-db-port]');
    process.exit(1);
}

const host = '127.0.0.1';
net.createServer({allowHalfOpen: true}, (client) => {
    const server = net.connect({host, port: upstreamPort, allowHalfOpen: true});
    client.on('error', () => server.destroy());
    server.on('error', () => client.destroy());
    client.on('close', () => { if (!server.writableEnded) server.destroy(); });
    server.on('close', () => { if (!client.writableEnded) client.destroy(); });
    client.pipe(server).pipe(client);
}).listen(port, host, () => {
    console.log(`Test proxy ready at http://${host}:${port}. Press Ctrl+C to disconnect clients.`);
});
