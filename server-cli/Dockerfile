FROM debian:stable-slim

# SIGUSR1 causes wildbound-server to initiate a graceful shutdown
STOPSIGNAL SIGUSR1

ARG PROJECTNAME=server-cli

# librust-backtrace+serde-dev = backtrace functionality
# iproute2 and net-tools for diagnostic purposes
RUN apt-get update \
    && export DEBIAN_FRONTEND=noninteractive \
    && apt-get install -y --no-install-recommends --assume-yes \
        ca-certificates \
        librust-backtrace+serde-dev \
        iproute2 \
        net-tools \
    && rm -rf /var/lib/apt/lists/*;

COPY ./wildbound-server /opt/wildbound-server
COPY ./assets/common /opt/assets/common
COPY ./assets/server /opt/assets/server
COPY ./assets/world /opt/assets/world

WORKDIR /opt

ENV RUST_BACKTRACE=full
ENTRYPOINT ["/opt/wildbound-server"]
