FROM node:24-alpine
WORKDIR /app
COPY config.mjs launch.mjs library.mjs network.mjs server.mjs ./
COPY web/ ./web/
USER 10001:10001
HEALTHCHECK --interval=15s --timeout=3s --start-period=5s --retries=3 \
  CMD ["wget", "-q", "-T", "2", "-O", "/dev/null", "http://127.0.0.1:8787/health/ready"]
CMD ["node", "/app/server.mjs"]
