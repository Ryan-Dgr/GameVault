FROM node:24-alpine
WORKDIR /app
COPY config.mjs library.mjs network.mjs server.mjs ./
COPY web/ ./web/
USER 10001:10001
CMD ["node", "/app/server.mjs"]
