# Deploying Thor to Kubernetes

Thor runs on the home k3s cluster and is served at `https://thor.omegacorp.us`. Merging to `main` builds the image and publishes the Helm charts. Argo CD then deploys them from thin wrapper charts in the `omegalulgames/deployment-charts` repository.

The commands use the `pride` context and the `thor` namespace.

## 1. What gets deployed

- Image: `ghcr.io/vilyan01/thor:sha-<7>`, where `<7>` is the start of the commit hash. `latest` is pushed too, but the chart never uses it by default.
- App chart: `oci://ghcr.io/vilyan01/charts/thor`
- Database chart: `oci://ghcr.io/vilyan01/charts/thor-db`

The database is a separate release, so removing the app never deletes data.

| Chart | Resource | Purpose |
|---|---|---|
| `thor` | Deployment `thor-web` | Web server, and the worker unless `worker.separate` is on |
| `thor` | Deployment `thor-worker` | Worker, only with `worker.separate: true` |
| `thor` | Service `thor`, Ingress `thor` | Traffic from the Cloudflare tunnel |
| `thor` | Job `thor-migrate` | Runs migrations before each deploy |
| `thor` | Job `thor-account` | Creates your account on the first deploy |
| `thor-db` | Cluster `thor-db` | Postgres, managed by CloudNativePG |
| `thor-db` | CronJob `thor-db-backup` | Nightly `pg_dump` |
| `thor-db` | PersistentVolumeClaim `thor-db-backups` | Holds the last 14 dumps |

## 2. Before the first deploy

Merge to `main` and wait for the Build and Charts workflows to finish.

### Package visibility

GHCR packages start out private. Choose one:

- **Public:** in the GitHub package settings, make `thor`, `charts/thor` and `charts/thor-db` public.
- **Private:** the cluster needs a pull secret and Argo CD needs access to the registry. Both take a classic GitHub token with the `read:packages` scope.

  Create the pull secret after the namespace below, and set `imagePullSecrets: [{name: ghcr-pull}]` in the app's values:

  ```sh
  kubectl --context pride -n thor create secret docker-registry ghcr-pull \
    --docker-server=ghcr.io \
    --docker-username=Vilyan01 \
    --docker-password='ghp_…'
  ```

  Register the charts in Argo CD the same way as `acie-charts-oci`:

  ```sh
  kubectl --context pride -n argocd create secret generic thor-charts-oci \
    --from-literal=name=thor-charts-oci \
    --from-literal=type=helm \
    --from-literal=enableOCI=true \
    --from-literal=url=ghcr.io/vilyan01/charts \
    --from-literal=username=Vilyan01 \
    --from-literal=password='ghp_…'
  kubectl --context pride -n argocd label secret thor-charts-oci \
    argocd.argoproj.io/secret-type=repository
  ```

### Namespace and secret

```sh
kubectl --context pride create namespace thor
kubectl --context pride -n thor create secret generic thor-secrets \
  --from-literal=JWT_SECRET="$(openssl rand -hex 32)" \
  --from-literal=SESSION_SECRET="$(openssl rand -base64 64 | tr -d '\n')" \
  --from-literal=OPENROUTER_API_KEY='sk-or-…' \
  --from-literal=ACCOUNT_PASSWORD='…'
```

`ACCOUNT_PASSWORD` is the password you will sign in with. The charts only refer to this secret by name, so no secret value goes into the wrapper repository.

## 3. Database (`thor-db`)

In `deployment-charts`, create `local/thor-db/Chart.yaml`:

```yaml
apiVersion: v2
name: thor-db
version: 0.1.0
dependencies:
  - name: thor-db
    version: 0.1.0
    repository: oci://ghcr.io/vilyan01/charts
```

Create `local/thor-db/values.yaml`. Overrides go under the `thor-db` key; the defaults are in `charts/thor-db/values.yaml` in this repository.

```yaml
thor-db: {}
```

Write `Chart.lock`, then commit and push:

```sh
helm dependency update local/thor-db
```

Apply the Argo CD application:

```yaml
apiVersion: argoproj.io/v1alpha1
kind: Application
metadata:
  name: thor-db
  namespace: argocd
  finalizers:
    - resources-finalizer.argocd.argoproj.io
spec:
  project: default
  source:
    repoURL: git@github.com:omegalulgames/deployment-charts.git
    path: local/thor-db
    targetRevision: HEAD
    helm:
      valueFiles:
        - values.yaml
  destination:
    server: https://kubernetes.default.svc
    namespace: thor
  syncPolicy:
    automated:
      prune: true
      selfHeal: true
```

Wait until the database is ready before you deploy the app:

```sh
kubectl --context pride -n thor wait --for=condition=Ready cluster/thor-db --timeout=10m
```

The app's migrations need the `vector` extension, and its database role may not create it, so run this once:

```sh
kubectl --context pride -n thor exec thor-db-1 -c postgres -- \
  psql -d thor -c 'CREATE EXTENSION IF NOT EXISTS vector'
```

Keep the name `thor-db`. Argo CD uses the application name as the release name, and the app reads its connection from the secret `<release>-app`. With another name, set `database.existingSecret` in the app's values to match.

The Postgres cluster and the backup volume stay when the release is deleted, and Argo CD never prunes them. To delete them and all their data:

```sh
kubectl --context pride -n thor delete cluster/thor-db pvc/thor-db-backups
```

## 4. App (`thor`)

Create `local/thor/Chart.yaml`:

```yaml
apiVersion: v2
name: thor
version: 0.1.0
dependencies:
  - name: thor
    version: 0.1.0
    repository: oci://ghcr.io/vilyan01/charts
```

Create `local/thor/values.yaml`. Take the tag from the Build workflow.

```yaml
thor:
  image:
    tag: sha-0123abc
  ingress:
    host: thor.omegacorp.us
  openrouter:
    model: <OpenRouter model id>
  account:
    email: you@example.com
    name: Your Name
```

Run `helm dependency update local/thor`, then commit and push. The application is the one from section 3 with two changes: `metadata.name: thor` and `path: local/thor`.

Each sync runs in this order:

1. `thor-migrate` updates the database schema. If it fails, the running version stays in place.
2. The Deployment rolls out.
3. `thor-account` creates your account if there is none.

The first step needs the database, so the `thor-db` application must be healthy first.

The Cloudflare tunnel already sends `*.omegacorp.us` to the ingress controller. No DNS or tunnel change is needed.

## 5. Without Argo CD

Put the settings from section 4 in `values.yaml` without the outer `thor:` key, then install both releases:

```sh
helm upgrade --install thor-db oci://ghcr.io/vilyan01/charts/thor-db --version 0.1.0 \
  --kube-context pride -n thor
kubectl --context pride -n thor wait --for=condition=Ready cluster/thor-db --timeout=10m
helm upgrade --install thor oci://ghcr.io/vilyan01/charts/thor --version 0.1.0 \
  --kube-context pride -n thor -f values.yaml
```

## 6. First sign-in

Open <https://thor.omegacorp.us/login> and sign in with `account.email` and the value of `ACCOUNT_PASSWORD`.

The account Job only acts when no account exists. Changing the secret or the values later does not change your account.

## 7. Releasing

**A new app build:** copy the `sha-` tag from the Build workflow into `thor.image.tag` in the wrapper, then commit and push.

**A chart change:**

1. In this repository, raise `version` in the chart's `Chart.yaml`. CI fails if a chart changed and its version did not. To check before committing:

   ```sh
   scripts/check-chart-versions.sh origin/main
   ```

2. After the merge, raise the dependency version in the wrapper's `Chart.yaml`, rerun `helm dependency update`, then commit and push.

## 8. Separate worker

By default one process serves pages and runs background jobs. To split them into two Deployments:

```yaml
thor:
  worker:
    separate: true
```

The workout panel then no longer updates by itself, because updates do not cross processes. Reload the page to see a new workout or review.

## 9. Mail

Mail is off by default. To send it through Resend, add the API key to the secret:

```sh
kubectl --context pride -n thor patch secret thor-secrets \
  -p '{"stringData":{"MAILER_PASSWORD":"re_…"}}'
```

Then turn it on in the wrapper's values:

```yaml
thor:
  mailer:
    enabled: true
```

> **Mail is not usable yet.** The sender address is still Loco's default, and the links in the mails include port 5150, which is not reachable from outside. The app must fix both first.

## 10. Backups and restore

A dump is written every night at 03:00 Los Angeles time to the `thor-db-backups` volume, as `/backups/thor-<UTC timestamp>.dump`. The last 14 are kept.

> **The dumps are on the same storage as the database.** They protect against bad data or a mistake, not against losing Longhorn. Copy one elsewhere if you need that.

To make a dump now and list what is on the volume:

```sh
kubectl --context pride -n thor create job --from=cronjob/thor-db-backup thor-db-backup-manual
kubectl --context pride -n thor wait --for=condition=Complete job/thor-db-backup-manual --timeout=5m
kubectl --context pride -n thor logs job/thor-db-backup-manual
kubectl --context pride -n thor delete job/thor-db-backup-manual
```

### Restoring a dump

This replaces the current data with the dump.

1. Pause automatic sync, or Argo CD will start the app again:

   ```sh
   kubectl --context pride -n argocd patch application thor --type merge \
     -p '{"spec":{"syncPolicy":{"automated":null}}}'
   ```

2. Stop the app. With `worker.separate`, also scale `deploy/thor-worker`.

   ```sh
   kubectl --context pride -n thor scale deploy/thor-web --replicas=0
   kubectl --context pride -n thor wait --for=delete pod \
     -l app.kubernetes.io/instance=thor,app.kubernetes.io/component=web --timeout=6m
   ```

3. Save this as `restore.yaml` and apply it with `kubectl --context pride apply -f restore.yaml`:

   ```yaml
   apiVersion: v1
   kind: Pod
   metadata:
     name: thor-db-restore
     namespace: thor
   spec:
     restartPolicy: Never
     automountServiceAccountToken: false
     securityContext:
       runAsUser: 26
       runAsGroup: 26
       fsGroup: 26
     containers:
       - name: restore
         image: ghcr.io/cloudnative-pg/postgresql:17.5
         command: ["sleep", "infinity"]
         env:
           - name: DATABASE_URL
             valueFrom:
               secretKeyRef:
                 name: thor-db-app
                 key: uri
         volumeMounts:
           - name: backups
             mountPath: /backups
     volumes:
       - name: backups
         persistentVolumeClaim:
           claimName: thor-db-backups
   ```

4. Pick a dump and restore it, replacing `<file>`:

   ```sh
   kubectl --context pride -n thor wait --for=condition=Ready pod/thor-db-restore --timeout=5m
   kubectl --context pride -n thor exec thor-db-restore -- ls -lh /backups
   kubectl --context pride -n thor exec thor-db-restore -- sh -c \
     'pg_restore --clean --if-exists --no-owner --dbname="$DATABASE_URL" /backups/<file>'
   ```

5. Delete the pod and turn automatic sync back on. Argo CD starts the app again.

   ```sh
   kubectl --context pride -n thor delete pod thor-db-restore
   kubectl --context pride -n argocd patch application thor --type merge \
     -p '{"spec":{"syncPolicy":{"automated":{"prune":true,"selfHeal":true}}}}'
   ```

6. If the dump is older than the running version, sync the `thor` application once by hand so that the migrations run.

## 11. Operating

Logs are JSON, and the cluster's log collector also sends them to Loki:

```sh
kubectl --context pride -n thor logs deploy/thor-web -f
kubectl --context pride -n thor logs job/thor-migrate
kubectl --context pride -n thor logs job/thor-account
```

The Jobs keep their logs until the next sync.

To run a task:

```sh
kubectl --context pride -n thor exec deploy/thor-web -- \
  /usr/app/thor-cli task agent:ask agent:trainer prompt:"How should I start?"
```

To rerun the migrations, sync the `thor` application in Argo CD.

A deploy can take up to five and a half minutes to stop the old pod, because a running AI job is allowed to finish. If a job is killed anyway, the workout panel offers a retry after 10 minutes.

## 12. Known gaps

- Thor emits no traces or metrics, only logs.
- Mail has the limits described in section 9.
- There is no backup outside the cluster.
