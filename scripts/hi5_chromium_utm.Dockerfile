FROM python:3.12-slim-bookworm
ENV PLAYWRIGHT_BROWSERS_PATH=/opt/pw-browsers PYTHONDONTWRITEBYTECODE=1
RUN apt-get update && apt-get install -y --no-install-recommends libatomic1 && python -m pip install --no-cache-dir playwright==1.65.3 Pillow==11.3.0 && python -m playwright install --with-deps --only-shell chromium && rm -rf /var/lib/apt/lists/* && chmod -R a+rX /opt/pw-browsers
WORKDIR /app
COPY scripts/hi5_chromium_utm_service.py scripts/hi5_chromium_utm_egress.py scripts/hi5_chromium_utm_isolated_smoke.py scripts/hi5_chromium_utm_session.py /app/
USER 10001:10001
