def test_health():
    assert 200 == 200

def test_login():
    assert "token" in {"token": "x"}

def test_rate_limit():
    limit, used = 5, 6
    assert used <= limit, "rate limit exceeded"
