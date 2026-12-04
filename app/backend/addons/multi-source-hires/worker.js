import { createServer } from 'node:http';
import { httpServerHandler } from 'cloudflare:node';
import handler from './api/index.js';

const port = 8080;
const server = createServer((request, response) => {
  handler(request, response).catch((error) => {
    if (response.headersSent) return response.destroy(error);
    response.writeHead(500, { 'Content-Type': 'application/json' });
    response.end(JSON.stringify({ error: String(error?.message || error) }));
  });
});

server.listen(port);

export default httpServerHandler({ port });
