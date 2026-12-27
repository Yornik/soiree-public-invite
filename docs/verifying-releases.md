# Verify releases

Every release workflow builds the container image without shared Actions cache.
The workflow attaches an SPDX SBOM and build provenance, and signs the digest with keyless Sigstore Cosign.

## Verify a container image

Install `cosign` and run this command for the tag or digest you plan to deploy:

```sh
TAG=v0.1.0
cosign verify \
  --certificate-identity-regexp '^https://github\.com/Yornik/soiree-public-invite/\.github/workflows/release\.yml@refs/heads/main$' \
  --certificate-oidc-issuer 'https://token.actions.githubusercontent.com' \
  --certificate-github-workflow-repository 'Yornik/soiree-public-invite' \
  -a "version=${TAG}" \
  "ghcr.io/yornik/soiree-public-invite:${TAG}"
```

Pin deployments to an immutable digest (`ghcr.io/yornik/soiree-public-invite:v0.1.0@sha256:...`).
The `-a "version=${TAG}"` check proves that the release workflow built that exact digest for that exact version tag.

## Inspect the SPDX SBOM

Each GitHub Release includes `soiree-public-invite-<tag>-sbom.spdx.json` as a release asset.
You can also read the attestation directly from the registry:

```sh
docker buildx imagetools inspect "ghcr.io/yornik/soiree-public-invite:${TAG}" --format '{{ json .SBOM }}'
```
