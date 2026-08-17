import { useEffect, useState } from 'react';

interface Props {
  onDone: () => void;
}

export default function OAuthCallback({ onDone }: Props) {
  const [status, setStatus] = useState('Connecting account...');

  useEffect(() => {
    const params = new URLSearchParams(window.location.search);
    const provider = params.get('provider');
    const success = params.get('success');

    if (!provider || success !== 'true') {
      setStatus('OAuth failed — missing parameters');
      return;
    }

    // The backend redirects back to the SPA root with tokens in the URL
    // (?oauth_complete=true&access_token=…&refresh_token=…). If we're still
    // on the callback screen, the tokens were already consumed by LoginFlow;
    // just confirm and move on.
    setStatus(`✅ ${provider} account linked!`);
    window.history.replaceState({}, '', '/');
    setTimeout(onDone, 1000);
  }, [onDone]);

  return (
    <div className="screen">
      <div className="empty-feed">
        <h2>OAUTH CALLBACK</h2>
        <p>{status}</p>
      </div>
    </div>
  );
}
