import "./platform";
import React, { useEffect, useState } from "react";
import { View, Text, Button, render } from "./renderer";
function App() {
  const [count, setCount] = useState(0);
  const [requestNumber, setRequestNumber] = useState(0);
  const [requestStatus, setRequestStatus] = useState("Loading request…");

  useEffect(() => {
    let active = true;
    const url = "https://jsonplaceholder.typicode.com/todos/1";
    setRequestStatus("Loading request…");
    console.log("[network] GET", url);
    fetch(url)
      .then(async (response) => {
        if (!response.ok) throw new Error(`HTTP ${response.status}`);
        const todo = await response.json();
        console.log("[network] Response", todo);
        if (active) setRequestStatus(`Todo ${todo.id}: ${todo.title}`);
      })
      .catch((error) => {
        console.error("[network] Request failed", error);
        if (active) setRequestStatus(`Request failed: ${error.message}`);
      });
    return () => { active = false; };
  }, [requestNumber]);

  console.log(count);

  return (
    <View>
      <Text>Hermes × React × GPUI</Text>
      <Text>{`Count: ${count}`}</Text>
      <Button onClick={() => setCount((c) => c + 1)}>Increment</Button>
      <Button onClick={() => setCount((c) => c - 1)}>Decrement</Button>
      <Button onClick={() => setCount(0)}>Reset</Button>
      <Text>{requestStatus}</Text>
      <Button onClick={() => setRequestNumber((n) => n + 1)}>Fetch again</Button>
    </View>
  );
}
render(<App />);
