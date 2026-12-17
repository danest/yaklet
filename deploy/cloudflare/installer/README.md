# Yaklet for your team

[![Deploy to Cloudflare](https://deploy.workers.cloudflare.com/button)](https://deploy.workers.cloudflare.com/?url=https://github.com/danest/yaklet/tree/main/deploy/cloudflare/installer)

1. Choose **Deploy to Cloudflare** and sign in. Use a fresh Worker name and R2 bucket. Enable R2 on your account if prompted.
2. Generate two different random strings with your password manager. Save both. Use at least 24 characters for `SETUP_TOKEN` and 32 for `VAULT_KEY`. Losing or changing the vault key makes existing vault data unreadable.
3. Deploy and open the Worker URL. Enter your email and setup token, then create your workspace. Keep the setup token private. It also allows owner recovery.
4. Invite teammates using sign-in links. For mobile, choose **Connect phone**, scan the QR code, check the server name, and sign in with a link from Settings.

Your Cloudflare account hosts the workspace and files. This is a fresh installation template. Keep existing deployments on their own migration history.

Shared mobile push is disabled in this build. Chat works without it.
