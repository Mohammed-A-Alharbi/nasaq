def post(store, body):
    return store.check_password(body["email"], body["password"])
