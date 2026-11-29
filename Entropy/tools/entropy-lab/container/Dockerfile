# The entropy lab's container (tasks/todo.md, M8 B1): NIST's SP800-90B_EntropyAssessment v1.1.8, built from its
# pinned commit (owner's approval, 2026-11-29: lab only, never shipped). The base image and the package archive are
# pi/os/container/Dockerfile's, which says when each was pinned; GitHub's archive of the commit is checked by SHA-256.
# From Entropy/:
#   docker build -t keepcrypt-entropy-lab:local tools/entropy-lab/container
#   docker run --rm --network none -v "$PWD/tools/entropy-lab:/tool:ro" -v LAB_DIR:/lab keepcrypt-entropy-lab:local \
#     python3 -I /tool/entropy_lab.py assess /lab --nist /opt/nist
FROM debian@sha256:a72b4433de1cf7d6bae0c4cee74d0547f58601a643b3375f070c51600d63b6b2

ENV DEBIAN_FRONTEND=noninteractive LANG=C.UTF-8 TZ=UTC
RUN rm -f /etc/apt/sources.list.d/debian.sources \
 && printf '%s\n' \
    'deb [check-valid-until=no] http://snapshot.debian.org/archive/debian/20261103T202439Z trixie main' \
    'deb [check-valid-until=no] http://snapshot.debian.org/archive/debian/20261103T202439Z trixie-updates main' \
    'deb [check-valid-until=no] http://snapshot.debian.org/archive/debian-security/20261103T160100Z trixie-security main' \
    > /etc/apt/sources.list \
 && printf 'Acquire::Retries "5";\nAPT::Install-Recommends "false";\n' > /etc/apt/apt.conf.d/90keepcrypt \
 && apt-get update \
 && apt-get install -y ca-certificates curl g++ libbz2-dev libdivsufsort-dev libgmp-dev libjsoncpp-dev libmpfr-dev \
    libssl-dev make python3 \
 && rm -rf /var/lib/apt/lists/*

# ARCH is not x86, so the Makefile adds no -march=native: the same code on every computer of one architecture.
RUN curl -fsSL --proto '=https' --tlsv1.2 -o /tmp/nist.tar.gz \
      https://github.com/usnistgov/SP800-90B_EntropyAssessment/archive/68ed165fd7a3eeef26b87a546ba23f338e82a3f3.tar.gz \
 && echo '067946993b73de947c435c48d811f5f9b2ce9084d8408512f263515816e19582  /tmp/nist.tar.gz' | sha256sum -c - \
 && mkdir /tmp/nist && tar -xzf /tmp/nist.tar.gz -C /tmp/nist --strip-components=1 \
 && make -C /tmp/nist/cpp ARCH=portable non_iid restart \
 && mkdir /opt/nist && cp /tmp/nist/cpp/ea_non_iid /tmp/nist/cpp/ea_restart /opt/nist/ \
 && cp /tmp/nist/README.md /opt/nist/ && cp -r /tmp/nist/bin /opt/nist/samples \
 && cp -r /tmp/nist/cpp/selftest/refdata /opt/nist/refdata \
 && rm -rf /tmp/nist /tmp/nist.tar.gz
