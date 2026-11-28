# Safety harness image: builds devdiskclean and runs the destructive paths
# against disposable fixtures inside the container.
FROM rust:1.88-slim-bookworm

RUN apt-get update \
 && apt-get install -y --no-install-recommends git ca-certificates jq \
 && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY Cargo.toml Cargo.lock ./
# Build dependencies against a stub so the layer is cached.
RUN mkdir -p src \
 && echo 'fn main() {}' > src/main.rs \
 && cargo build --release \
 && rm -rf src

COPY src ./src
COPY tests ./tests
# COPY preserves host mtimes, which can make cargo skip rebuilding the crate
# over the stub above. Touch the sources so the real binary is always built.
RUN find src tests -name '*.rs' -exec touch {} + \
 && cargo test --release \
 && cargo build --release \
 && cp target/release/devdiskclean /usr/local/bin/devdiskclean \
 && test -x /usr/local/bin/devdiskclean

COPY docker/fixture.sh /usr/local/bin/fixture.sh
RUN chmod +x /usr/local/bin/fixture.sh

ENTRYPOINT ["/usr/local/bin/fixture.sh"]
