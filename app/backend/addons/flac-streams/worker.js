import { httpServerHandler } from 'cloudflare:node';
import { server } from './server.js';

const port = 8080;
server.listen(port);

export default httpServerHandler({ port });
