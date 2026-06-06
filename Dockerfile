# Dockerfile for Velo compiler CI
# Build stage – compile the compiler and run tests
FROM rust:latest AS builder
WORKDIR /app
# Install clang (required for final linking of generated binaries)
RUN apt-get update && apt-get install -y clang && rm -rf /var/lib/apt/lists/*
COPY . .
# Run the test suite (unit, functional, integration)
RUN cargo test --release
