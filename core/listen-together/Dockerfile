FROM node:24-bookworm-slim
WORKDIR /app
ENV NODE_ENV=production PORT=10000
COPY package.json package-lock.json ./
RUN npm ci --omit=dev --ignore-scripts && npm cache clean --force
COPY src/core.mjs src/render.mjs ./src/
USER node
EXPOSE 10000
CMD ["node", "src/render.mjs"]
