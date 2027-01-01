{{- define "thor.name" -}}
{{- default .Chart.Name .Values.nameOverride | trunc 63 | trimSuffix "-" }}
{{- end }}

{{- define "thor.fullname" -}}
{{- if .Values.fullnameOverride }}
{{- .Values.fullnameOverride | trunc 63 | trimSuffix "-" }}
{{- else }}
{{- $name := default .Chart.Name .Values.nameOverride }}
{{- if contains $name .Release.Name }}
{{- .Release.Name | trunc 63 | trimSuffix "-" }}
{{- else }}
{{- printf "%s-%s" .Release.Name $name | trunc 63 | trimSuffix "-" }}
{{- end }}
{{- end }}
{{- end }}

{{- define "thor.selectorLabels" -}}
app.kubernetes.io/name: {{ include "thor.name" . }}
app.kubernetes.io/instance: {{ .Release.Name }}
{{- end }}

{{- define "thor.labels" -}}
helm.sh/chart: {{ printf "%s-%s" .Chart.Name .Chart.Version | replace "+" "_" | trunc 63 | trimSuffix "-" }}
{{ include "thor.selectorLabels" . }}
app.kubernetes.io/version: {{ .Values.image.tag | quote }}
app.kubernetes.io/managed-by: {{ .Release.Service }}
{{- end }}

{{- define "thor.image" -}}
{{ .Values.image.repository }}:{{ required "image.tag is required, e.g. sha-0123abc" .Values.image.tag }}
{{- end }}

{{/*
Loading config/production.yaml reads every variable, so all containers get the
same set.
*/}}
{{- define "thor.env" -}}
- name: HOST
  value: {{ printf "https://%s" (required "ingress.host is required" .Values.ingress.host) | quote }}
- name: LOG_LEVEL
  value: {{ .Values.logLevel | quote }}
- name: DB_AUTO_MIGRATE
  value: "false"
- name: DATABASE_URL
  valueFrom:
    secretKeyRef:
      name: {{ .Values.database.existingSecret }}
      key: {{ .Values.database.uriKey }}
- name: QUEUE_URL
  valueFrom:
    secretKeyRef:
      name: {{ .Values.database.existingSecret }}
      key: {{ .Values.database.uriKey }}
- name: JWT_SECRET
  valueFrom:
    secretKeyRef:
      name: {{ .Values.existingSecret }}
      key: JWT_SECRET
- name: SESSION_SECRET
  valueFrom:
    secretKeyRef:
      name: {{ .Values.existingSecret }}
      key: SESSION_SECRET
- name: OPENROUTER_API_KEY
  valueFrom:
    secretKeyRef:
      name: {{ .Values.existingSecret }}
      key: OPENROUTER_API_KEY
- name: OPENROUTER_MODEL
  value: {{ required "openrouter.model is required" .Values.openrouter.model | quote }}
{{- if .Values.mailer.enabled }}
- name: MAILER_ENABLED
  value: "true"
- name: MAILER_HOST
  value: {{ .Values.mailer.host | quote }}
- name: MAILER_PORT
  value: {{ .Values.mailer.port | quote }}
- name: MAILER_USER
  value: {{ .Values.mailer.user | quote }}
- name: MAILER_PASSWORD
  valueFrom:
    secretKeyRef:
      name: {{ .Values.existingSecret }}
      key: MAILER_PASSWORD
{{- end }}
{{- end }}

{{- define "thor.podSecurityContext" -}}
runAsNonRoot: true
runAsUser: 10001
runAsGroup: 10001
seccompProfile:
  type: RuntimeDefault
{{- end }}

{{- define "thor.containerSecurityContext" -}}
allowPrivilegeEscalation: false
readOnlyRootFilesystem: true
capabilities:
  drop: [ALL]
{{- end }}
