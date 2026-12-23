#!/bin/sh
# Extract a private Debian 11 sysroot. Never install these files on the host.
set -eu
mkdir -p "$1"
cd "$1"
base=https://deb.debian.org/debian/pool/main/g
for name in libc6 libc6-dev; do
  curl -fSL "$base/glibc/${name}_2.31-13+deb11u11_amd64.deb" -o "$name.deb"
done
curl -fSL "$base/gcc-10/libgcc-s1_10.2.1-6_amd64.deb" -o gcc.deb
sha256sum -c <<'SUMS'
e478f2709d8474165bb664de42e16950c391f30eaa55bc9b3573281d83a29daf  gcc.deb
e7f7b45d9c5cfcf37609f0b6efd3c645272c812144703af89dfd32218fcb0fd3  libc6-dev.deb
05f7264da867b37f4c5ce49266b558ea1e81e05a9464f623152fca70f3550282  libc6.deb
SUMS
for name in libc6 libc6-dev gcc; do dpkg-deb -x "$name.deb" root; done
cd root
ln -sfn ../lib/x86_64-linux-gnu/ld-2.31.so lib64/ld-linux-x86-64.so.2
ln -sfn libgcc_s.so.1 lib/x86_64-linux-gnu/libgcc_s.so
for f in usr/lib/x86_64-linux-gnu/*.so; do
  target=$(readlink "$f" || true)
  case "$target" in /lib/*) ln -sfn "../../..$target" "$f" ;; esac
done
