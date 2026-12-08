#!/bin/bash
cd /home/korendian/Bytescape/bytescape-server
export $(grep -v '^#' .env | xargs)
export RUST_LOG=info
exec ./target/release/bytescape-server