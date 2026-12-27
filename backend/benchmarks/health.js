import http from "k6/http";
import { check, sleep } from "k6";
export const options = {
  vus: 8, duration: "30s",
  thresholds: { checks: ["rate==1"], http_req_duration: ["p(95)<250"] },
};
export default function () {
  const response = http.get(`${__ENV.BASE_URL || "http://127.0.0.1:8080"}/health`);
  check(response, { healthy: r => r.status === 200 && r.json("status") === "ok" });
  sleep(0.1);
}
